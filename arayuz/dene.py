"""Arayüzü pencere açmadan, gerçek motor ve kota harcamayan sahte yapay zekâyla dener. Görüntüler `target/dene` altına yazılır.
    cargo build --features deneme && python dene.py [senaryo ...]     
    python dene.py gercek claude codex antigravity                 az da olsa kota harcar
(motorun hata ayıklama derlemesi gerekir; yeri: MOTOR)
"""
import json, os, shutil, subprocess, sys, tempfile, time
from concurrent.futures import ThreadPoolExecutor

BURA = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(BURA, "..", "motor"))
import dene as m
m.EXE = os.environ.get("MOTOR", m.EXE); os.environ.setdefault("SOHBET_DIL", "tr")
EXE, CIKTI = os.path.join(BURA, "target", "debug", "sohbet-arayuz.exe"), os.path.join(BURA, "target", "dene")
yaz, soz, SON = m.yaz, m.soz, m.SON
AC = yaz({"type": "system", "subtype": "init", "session_id": "o"})
ARKA = lambda n: yaz({"type": "system", "subtype": "background_tasks_changed", "tasks": [{}] * n})
BEKLE = "do{$l=[Console]::In.ReadLine()}while($l -notmatch 'control_response');$v=ConvertFrom-Json $l;"
YANKI = "[Console]::Out.WriteLine((@{type='assistant';message=@{content=@(@{type='text';text=[string](%s)})}}|ConvertTo-Json -Compress -Depth 9));"
def ist(arac, girdi): return yaz({"type": "control_request", "request_id": "r1", "request": {"subtype": "can_use_tool", "tool_name": arac, "input": girdi}})
def arac(i, ad, girdi, cikti): return yaz({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": i, "name": ad, "input": girdi}]}}) + yaz({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": i, "content": cikti}]}})
METIN = "## Neden\nBoşluk **ölçek** yüzünden bozuluyor, `yerlesim.rs` içinde:\n\n- Hesap tam piksele oturmalı\n- [Belge](https://example.com) da öyle diyor\n\n```rust\nlet x = (en / 2.0).round();\n```\n\n| Ekran | Durum |\n|---|---|\n| %100 | iyi |\n| %125 | bozuk |"

# ad: (hazırlık mesajı, arayüz adımları, çıktıda aranan)
SENARYO = {
    "yanit": (AC + arac("t1", "Read", {"file_path": "src/yerlesim.rs"}, "içerik") + arac("t2", "Bash", {"command": "cargo test"}, "12 test geçti") + soz(METIN) + "Set-Content a.txt yeni;Set-Content b.txt (1..30);" + SON,
        "ilk|;bekle|800;cek|{c}.bmp;blok|ac,adim;blok|adim-ac,satir;blok|ac,degisen;blok|dosya-ac,dosya;bekle|900;cek|{c}-acik.bmp;dok|;blok|geri,degisen;bekle|3500;dok|;cek|{c}-geri.bmp",
        ["1 dosya okudu, 1 komut çalıştırdı", "ayrinti | 12 test geçti", "2 dosya değişti", "+1", "2 dosya eski hâline döndü"]),
    # Fareyle seçilen yazı Ctrl+C ile kopyalanır, nota yapıştırılarak okunur (denemenin panosu ayrıdır). Bağlantının üstünden sürüklemek onu açmaz
    "secme": (AC + soz(METIN) + SON, "ilk|;bekle|900;" + "".join(f"surukle|{x};{'cek|{c}.bmp;' if ad == 'paragraf' else ''}ctrl|c;notlar|;bekle|400;ctrl|v;bekle|100;not|;notlar|;bekle|400;"
        for ad, x in (("paragraf", "379,320,800,320"), ("baslik", "379,288,600,288"), ("madde", "402,380,700,380"), ("hucre", "387,524,600,524"), ("ben", "543,204,1110,204"))),
        ["not Boşluk ölçek yüzünden bozuluyor, yerlesim.rs içinde:Neden\n", "içinde:NedenBelge da öyle diyor%100[Console]::Out.WriteLine('{\"type\": \"result\""]),
    # Fare satırın üstündeyken düğmeler başlığın üstüne binmez
    "satir": (AC + soz("Tamam.") + SON, "ilk|;bekle|900;ad|Tarayıcıda hesabım açıldı ama giriş görünmüyor;bekle|400;cek|{c}.bmp;tikla|100,176;bekle|300;cek|{c}-ustunde.bmp;dok|", ["Tamam."]),
    # Yukarı çıkınca aşağı düğmesi gelir, basınca sayfa kayarak dibe iner
    "asagi": (AC + soz(METIN * 6) + SON, "ilk|;bekle|900;uzak|dip;tekerlek|900,700;bekle|400;uzak|yukari;cek|{c}.bmp;tikla|748,634;bekle|60;kare|{c}-yolda.bmp;bekle|1200;uzak|sonra;cek|{c}-son.bmp",
        ["uzak dip: false", "uzak yukari: true", "uzak sonra: false"]),
    "izin": (AC + soz("Bakıyorum.") + ist("Bash", {"command": "Remove-Item eski -Recurse"}) + BEKLE + YANKI % "'karar:'+$v.response.response.behavior" + SON,
        "ilk|;bekle|900;dok|;cek|{c}.bmp;blok|izin,izin;bekle|2500;dok|", ["izin | İzin istiyor: Bash | Remove-Item eski -Recurse", "p |  |", "alt | "]),
    "soru": (AC + ist("AskUserQuestion", {"questions": [{"question": "Hangi renk?", "header": "h", "options": [{"label": "Mavi", "description": "Sakin"}, {"label": "Kırmızı", "description": ""}]}]}) + BEKLE + YANKI % "'secilen:'+$v.response.response.updatedInput.answers.'Hangi renk?'" + SON,
        "ilk|;bekle|900;dok|;cek|{c}.bmp;blok|secenek,secenek;bekle|2500;dok|", ["soru | Hangi renk?", "secenek | Mavi | Sakin", "alt | "]),
    "sira": (AC + soz("Başladım.") + "Start-Sleep 20;" + SON,
        "ilk|;bekle|900;gonder|" + soz("ikinci").replace(";", "") + ";bekle|900;dok|;cek|{c}.bmp;durdur|;bekle|1800;dok|;cek|{c}-dur.bmp", ["canli | ", "sira | ", "not | Durduruldu."]),
    "araya": (AC + soz("once") + "do{$l=[Console]::In.ReadLine()}while($l -notmatch 'ARAYA');Start-Sleep 1;$v=ConvertFrom-Json $l;[Console]::Out.WriteLine((@{type='user';isReplay=$true;message=$v.message}|ConvertTo-Json -Compress -Depth 9));" + YANKI % "'duydum '+$v.message.content" + SON,
        "ilk|;bekle|900;araya|ARAYA gir;bekle|3500;dok|", ["ben | ARAYA gir", "alt | "]),
    # Enter süren işe hemen iletir, Ctrl+Enter sıraya koyar
    "enter": (AC + soz("once") + "do{$l=[Console]::In.ReadLine()}while($l -notmatch 'ARAYA');Start-Sleep 1;$v=ConvertFrom-Json $l;[Console]::Out.WriteLine((@{type='user';isReplay=$true;message=$v.message}|ConvertTo-Json -Compress -Depth 9));Start-Sleep 6;" + SON,
        "ilk|;bekle|900;yaz|SIRAYA;ctrl|\n;bekle|600;yaz|ARAYA\n;bekle|1500;dok|;cek|{c}.bmp", ["sira | SIRAYA", "ben | ARAYA"]),
    # Çok satırlı komut, açılan listede tek satırda durur
    "cokluk": (AC + arac("t1", "Bash", {"command": "cd /c/Projeler/Sohbet; n=$(git log -1 --format=%an)\ngit add -u && git commit -q -m \"Uzun bir kayıt mesajı, satıra sığmaz ve devam eder\"\ngit push"}, "") + arac("t2", "Bash", {"command": "cargo test"}, "tamam") + soz("Bitti.") + SON,
        "ilk|;bekle|800;blok|ac,adim;bekle|500;dok|;cek|{c}.bmp", ["format=%an) git add -u"]),
    # Sırada bekleyen mesaj düğmeyle hemen işe girer
    "hemen": (AC + soz("once") + "do{$l=[Console]::In.ReadLine()}while($l -notmatch 'ARAYA');Start-Sleep 1;$v=ConvertFrom-Json $l;[Console]::Out.WriteLine((@{type='user';isReplay=$true;message=$v.message}|ConvertTo-Json -Compress -Depth 9));" + YANKI % "'duydum '+$v.message.content" + SON,
        "ilk|;bekle|900;gonder|ARAYA gir;bekle|900;dok|;cek|{c}.bmp;blok|sira-hemen,sira;bekle|3500;dok|", ["sira | ARAYA gir", "ben | ARAYA gir", "alt | "]),
    "liste": (AC + soz("x") + SON, "ilk|;bekle|600;ad|Yeni adı;bekle|500;liste|ad;ara|dock;liste|klasorle;ara|yok böyle;liste|bos;ara|;tikla|222,176;bekle|400;tikla|200,247;bekle|300;cek|{c}.bmp;yaz|Elle yazılan\n;bekle|500;liste|elle",
        ["liste ad: Yeni adı", "liste klasorle: Yeni adı", "liste elle: Elle yazılan"]),
    # Model menüsü, favori, ikinci hesap, limitler: bilgiler tohumlanır, gerçek program çalışmaz
    "menu": (None, "bekle|900;sec|model,claude|haiku;efor|1;tikla|450,445;bekle|500;cek|{c}.bmp;menu|limit;bekle|500;cek|{c}-limit.bmp;menu|;favori|codex|gpt-a;favori|claude:abc-1|opus;favori|claude|haiku;bekle|500;ctrl|2;bekle|300;secili|;menu|model;bekle|500;cek|{c}-favori.bmp;aramodel|opu;secenekler|",
        ["secili claude:abc-1|opus", "Masaüstü: 5 saat %81", "secenek claude|opus", "secenek claude:abc-1|opus"]),
    # Menüyü düzenleme: tek model ve bütün kaynak gizlenir, gizlenen menüde, aramada ve favoride yok; geri gelir. OpenCode'da izin okumaya iner
    "modeller": (None, "bekle|900;sec|model,claude|haiku;favori|claude|opus;bekle|400;menu|model;gizle|claude|opus;gizle|codex;bekle|500;secenekler|;yonet|1;bekle|400;cek|{c}.bmp;yonet|0;bekle|300;gizle|codex;bekle|400;cek|{c}-menu.bmp;aramodel|opus;secenekler|;menu|;sec|izin,sor;sec|model,opencode|y/hizli;bekle|300;bildirim|;cek|{c}-opencode.bmp",
        ["secenek claude|haiku", "secenek opencode|y/hizli | Qwen4 Hızlı", "secenek claude:abc-1|opus", "OpenCode modelleri"]),
    # Kor şeridi: durağa basınca o düzey, uçların dışına basınca uç düzey seçilir; bırakılan modelin eforu yoksa tutamak çizilmez
    "efor": (None, "bekle|900;sec|model,claude|opus;bekle|400;tikla|920,473;bekle|600;secili|;cek|{c}.bmp;tikla|381,473;bekle|600;secili|;tikla|1060,473;bekle|600;secili|;sec|model,claude|yok;bekle|400;cek|{c}-yok.bmp",
        ["| Çok yüksek", "| Hafif", "| Azami"]),
    # Yanıt bitip arkada iş kalınca "Yazıyor" denmez; iş bitince yanıt kapanır
    "arka": (AC + ARKA(1) + soz("Cevap hazır") + SON + "Start-Sleep 6;" + ARKA(0) + AC + soz("Hepsi bitti") + SON, "ilk|;bekle|1500;dok|;cek|{c}.bmp;bekle|8000;dok|;gonder|" + (AC + ARKA(1) + soz("İkinci cevap") + SON + "Start-Sleep 9").replace(";", "\n") + ";bekle|3500;dok|",
        ["canli | Yanıt tamam, arkada iş sürüyor", "alt | ", "Start-Sleep 9 | \np |  | \ncanli | Yanıt tamam"]),
    # Yarım yazı ve ek kendi sohbetinde bekler; sekme değişince de. Yeni sohbet kurulurken yazılan onunla gider
    "taslak": (None, "bekle|900;ilk|;bekle|400;yaz|yarim;ek|{r}\\ayarlar.json;kutu|bir;ac|;kutu|yeni;yaz|baska;ilk|;kutu|don;sekme|1;kutu|yonetim;yaz|sefe;sekme|0;kutu|son;sekme|1;kutu|sef;sekme|0;ac|;kutu|yenidon;gonder|" + (soz("x") + SON).replace(";", "\n") + ";yaz|sonraki;bekle|2500;kutu|kuruldu;ac|;kutu|bos",
        ["kutu bir: yarim | ayarlar.json", "kutu yeni:  | \n", "kutu don: yarim | ayarlar.json", "kutu yonetim:  | \n", "kutu son: yarim | ayarlar.json", "kutu sef: sefe | \n", "kutu yenidon: baska | \n", "kutu kuruldu: sonraki | \n", "kutu bos:  | \n"]),
    # Sohbet silme: menüden; açık sohbet kapanır, listeden çıkar
    "sil": (None, "bekle|900;ilk|;bekle|300;sagtik|100,178;bekle|600;cek|{c}.bmp;tikla|200,328;bekle|700;liste|son;dok|;bildirim|;cek|{c}-son.bmp", ["bildirim Sohbet Geri Dönüşüm Kutusu'na gitti."]),
    # Not klasörleri: açma, adlandırma, menüden koyma, kapatma, arama, kaldırma
    "notklasor": (None, "bekle|900;notlar|;bekle|500;yaz|Alışveriş~süt;bekle|900;tikla|224,62;yaz|Fikirler~bir;bekle|900;tikla|100,103;bekle|700;yaz|Ev\n;bekle|700;liste|yeni;koy|Alışveriş,Ev;bekle|600;liste|icinde;cek|{c}.bmp;sagtik|100,179;bekle|600;cek|{c}-menu.bmp;menu|;"
        "surukle|100,250,100,145;bekle|700;liste|suruklendi;grup|kapali,Ev;bekle|700;liste|kapali;ara|süt;liste|ara;ara|;koy|Fikirler,yok;bekle|500;grup|sil,Ev;bekle|600;liste|sil",
        ["liste yeni: Ev | boş", "liste icinde: Alışveriş", "| klasörde", "liste suruklendi: Ev | 2", "liste kapali: Ev | 2", "liste ara: Alışveriş"]),
    # Notlar: yazılan 600 ms sonra diskte, kapanırken son harfler de gider, silinen listeden düşer
    "notlar": (None, "bekle|900;notlar|;bekle|500;cek|{c}-bos.bmp;yaz|Alışveriş~süt, ekmek;bekle|1000;tikla|224,62;yaz|İkinci not~uzun satır;bekle|1000;liste|iki;satir|Alışveriş;not|;yaz|X;bekle|900;cek|{c}.bmp;ara|ekmek;liste|ara;ara|;tikla|194,137;bekle|700;liste|silindi;cek|{c}-sil.bmp;notlar|;bekle|300;liste|donus;notlar|;satir|İkinci;yaz|SON",
        ["liste iki: İkinci not", "liste iki: Alışveriş", "not Alışveriş~süt, ekmek", "liste ara: XAlışveriş", "liste silindi: İkinci not", "liste donus: Simge aralığını düzelt"]),
    # Başka programda bekletilen konuşma listede, tıklayınca sözleriyle açılır
    "devam": (None, "bekle|1500;liste|ilk;sonra|Simge;bekle|500;liste|sonra;cek|{c}.bmp;satir|Fan;bekle|900;dok|;cek|{c}-acik.bmp;sonra|Kurulum;bekle|900;liste|son",
        ["liste ilk: Devam edilecekler", "liste ilk: Fan ayarı", "liste ilk: Kurulum", "liste sonra: Simge aralığını düzelt", "ben | Fan neden dönüyor?", "liste son: Fan ayarı"]),
    # Icarus sekmesi: soru küçük sohbette cevaplanır, kayıt seçilip konuşulur, değişiklik geri alınır, öteki sekmedeki sohbet yerinde kalır
    "icarus": (None, "ilk|;bekle|500;yaz|yarım yazı;tikla|221,29;bekle|900;cek|{c}.bmp;dokyazi|;gonder|" + (AC + soz("Tamam, kaydettim." + m.bolum({"op": "approve", "id": "f-5"})) + SON).replace(";", "\n") + ";bekle|3500;kayitlar|onay;cek|{c}-cevap.bmp;blok|hafiza-geri,hafiza;bekle|900;kayitlar|geri;dokyazi|;tikla|100,137;bekle|500;cek|{c}-liste.bmp;tikla|500,349;bekle|400;cek|{c}-hafiza.bmp;dokyazi|;ara|çay;kayitlar|ara;ara|;menu|model;bekle|500;cek|{c}-model.bmp;menu|;boy|820x600;bekle|400;cek|{c}-dar.bmp;sayfa|hafiza;bekle|300;cek|{c}-dar-liste.bmp;sayfa|ana;bekle|500;cek|{c}-dar-ana.bmp;menu|model;bekle|400;cek|{c}-dar-model.bmp;menu|;liste|hafiza;tikla|148,29;bekle|500;liste|sohbet;cek|{c}-sohbet.bmp",
        ["Kahveyi sütlü seviyor” diye not", "180 Hz yenileme hızına sahip” kaydına bakıyoruz.", "kayit onay: Tercihlerin  1", "Geri alındı", "kayit geri: Sorularım  2", "kayit ara: Çayı", "liste hafiza: Hafıza sohbetleri", "liste sohbet: Simge aralığını düzelt"]),
    # Yeni kullanıcı: Claude bağlı, Codex girişsiz, Gemini kurulu değil; panelde düğmeleri, modellerde durumları görünür
    "giris": (None, "bekle|900;menu|limit;bekle|500;cek|{c}.bmp;menu|model;bekle|500;cek|{c}-model.bmp;secenekler|;menu|", ["giriş yapılmadı", "kurulu değil"]),
    # Dil satırı: İngilizceye geçer, geri döner; sohbet adı çevrilmez
    "dil": (None, "bekle|900;sekme|2;bekle|600;cek|{c}-tr.bmp;dil|en;bekle|300;cek|{c}-en.bmp;tikla|100,235;bekle|300;cek|{c}-geri.bmp;dil|en2;sekme|0;bekle|300;liste|en;dil|tr", ["dil en: Version", "dil en2: Version", "liste en: Simge aralığını düzelt | now", "dil tr: Sürüm"]),
    # Hafıza sayfası: süzme, hızlı ekleme, elle düzeltme ve arşiv (geri alınır), geçtiği konuşma, konular, eski konuşmalarda arama
    "hafiza": (None, "bekle|900;sekme|2;bekle|500;sayfa|hafiza;bekle|700;cek|{c}.bmp;tur|preference;bekle|200;kayitlar|tur;tur|;proje|sohbet;bekle|200;kayitlar|proje;cek|{c}-proje.bmp;proje|;tikla|1070,152;bekle|400;cek|{c}-projeler.bmp;tikla|500,600;tikla|600,234;bekle|300;tikla|600,110;yaz|Kullanıcı deniz sever.\n;bekle|900;gerisoz|ekle;kayitlar|ekle;gerial|;bekle|900;kayitlar|eklegeri;"
        "elle|duzenle,Uygulamada;bekle|300;cek|{c}-duzenle.bmp;elle|kaydet,Uygulamada,Kullanıcı yeni tasarımı seçti.;bekle|900;kayitlar|duzelt;cek|{c}-geri.bmp;elle|arsivle,Yeni tasarımı;bekle|900;gerisoz|arsiv;kayitlar|arsiv;elle|arsivle,Kahveyi;bekle|900;gerisoz|ret;"
        "kayit|Düşük;bekle|700;cek|{c}-kaynak.bmp;elle|oku,Düşük;bekle|700;okunan|kaynak;cek|{c}-oku.bmp;sayfa|hafiza;bolum|konu;bekle|700;cek|{c}-konular.bmp;elle|bas,Dock;bekle|400;okunan|konu;cek|{c}-konu.bmp;bolum|eski;bekle|400;kayitlar|eski;cek|{c}-eski.bmp;ara|sıcaklık;bekle|1300;kayitlar|ara;elle|bas,Biten;bekle|700;okunan|eski;ara|;boy|820x600;sayfa|hafiza;bekle|500;cek|{c}-dar.bmp",
        ["kayit tur: Çayı şekersiz", "kayit proje: Projelerin  1", "geri ekle: Aklımda: Deniz sever.", "kayit ekle: Deniz sever.", "kayit duzelt: Yeni tasarımı seçti.", "geri arsiv: Eskiye ayırdım", "geri ret: Kaydetmedim", "okunan kaynak: Fan ayarı", "oku konu: li", "kayit eski: Fan ayarı", "kayit ara: Konuşma içinde geçenler  2", "okunan eski: Biten"]),
    # Kota dolunca üyede ve yöneticide saat yazar, yenilenince kendiliğinden sürer
    "kota": (None, "bekle|900;sekme|1;bekle|400;satir|Şef;bekle|700;yonetim|once;liste|once;cek|{c}.bmp;bekle|15000;yonetim|sonra;liste|sonra;cek|{c}-sonra.bmp",
        ["uye once: Renk işi | Kota doldu | {saat} sularında kendiliğinden sürer.", "Yöneticinin kotası doldu. {saat} sularında", "uye sonra: Renk işi"]),
    # Yönetim: seçilip kurulur, soru ortadan cevaplanır, üye açılıp dönülür, dal birleşir, ayar değişir
    "yonetim": (None, "bekle|900;tikla|184,29;bekle|500;gonder|x;bekle|300;bildirim|;yonsec|Renk;yonsec|Dal;yonsec|Gece;bekle|300;cek|{c}-kur.bmp;gonder|{yonetici};bekle|6500;yonetim|ilk;liste|yon;dok|;cek|{c}.bmp;yonblok|sohbet-ac,kimden;bekle|700;cek|{c}-uye.bmp;yonblok|fark-ac,birlestir;bekle|300;yonetim|fark;yonblok|secenek,secenek;bekle|2500;yonblok|birlestir,birlestir;bekle|2500;yonetim|son;yonduzenle|1;yonsec|Gece;bekle|300;cek|{c}-ayar.bmp;yonkaydet|;bekle|900;yonetim|kayit;yondurdur|;bekle|600;yonetim|durdu;sinir|0;boy|820x600;bekle|500;cek|{c}-dar.bmp;sekme|0;bekle|400;liste|sohbet",
        ["Önce yöneteceği sohbetleri", "uye ilk: Renk işi | Soruyor | Hangi renk?", "bekleyen ilk: birlestir | Bu iş ana dalına alınsın mı? | Denendi~1 dosya değişti: b.txt", "bekleyen ilk: soru | Hangi renk?", "liste yon: Yöneticiler", "bekleyen fark: ayrinti", "uye son: Renk işi | Boşta | secilen:Mavi", "uye kayit: Dal işi", "yonetim durdu:"]),
    # Efor ve model sohbete aittir: gönderilmeden başka sohbete geçilse de dönünce durur, ötekine bulaşmaz
    "gecis": (None, "bekle|900;sekme|1;satir|Bir;bekle|600;secili|a;satir|İki;bekle|600;secili|b;efor|3;satir|Bir;bekle|600;secili|a2;efor|4;satir|İki;bekle|600;secili|b2;cek|{c}.bmp;satir|Bir;bekle|600;secili|a3",
        ["secili a: claude|opus | Hafif", "secili b: claude|opus | Orta", "secili a2: claude|opus | Hafif", "secili b2: claude|opus | Çok yüksek", "secili a3: claude|opus | Azami"]),
    # Klasör: iki sohbet seçilip yeni klasöre alınır, klasör ve sohbet sabitlenir, klasör kaldırılınca sohbetler kalır
    "klasor": (None, "bekle|900;tikla|188,62;bekle|300;satir|Renk;satir|Dal;bekle|300;cek|{c}-sec.bmp;tikla|66,781;bekle|600;cek|{c}-menu.bmp;yaz|Akşam\n;bekle|900;liste|al;sectir|;satir|Simge;secilenler|sabit;bekle|600;liste|sabit;cek|{c}.bmp;grup|sabit,Akşam;bekle|500;liste|ust;ara|akşam;liste|ara;ara|;grup|sil,Akşam;bekle|600;liste|sil",
        ["liste al: Akşam", "liste sabit: Sabitlenenler", "liste ara: Dal işi", "liste sil: Renk işi"]),
    # Klasör fareyle: yeni klasör, içine sürükleme, sağ tık menüsü, kapatma, dışarı sürükleme
    "tasima": (None, "bekle|900;tikla|100,103;bekle|700;yaz|İşler\n;bekle|700;liste|yeni;surukle|100,216,100,145;bekle|600;liste|bir;tut|100,250,100,180;cek|{c}.bmp;birak|100,180;bekle|600;liste|iki;"
        "sagtik|100,284;bekle|500;cek|{c}-menu.bmp;tikla|200,499;bekle|700;liste|uc;tikla|166,318;bekle|600;liste|sabit;tikla|60,217;bekle|600;liste|kapali;cek|{c}-kapali.bmp;tikla|60,217;bekle|600;surukle|100,250,100,600;bekle|700;liste|cikan;sagtik|100,356;bekle|500;tikla|200,411;bekle|500;yaz|Yeni ad\n;bekle|700;liste|ad;tikla|100,356;bekle|500;gonder|Start-Sleep 9;bekle|1800;liste|surer;cek|{c}-son.bmp",
        ["liste yeni: İşler | boş", "liste bir: İşler | 1\nliste bir: Gece işi | şimdi | klasörde", "liste iki: İşler | 2", "liste iki: Dal işi | şimdi | klasörde", "liste uc: İşler | 3", "liste sabit: Simge aralığını düzelt | şimdi | sabit", "liste kapali: İşler | 3\nliste cikan: ", "liste cikan: İşler | 2", "liste ad: Yeni ad", "liste surer: Yeni ad | çalışıyor"]),
    # Bölümler: Devam edilecekler ve Sabitlenenler küçülerek kapanır, içine klasör konur, başka programdaki konuşma sürüklenince klasöre girer
    "bolum": (None, "bekle|1200;sonra|Simge;bekle|500;satir|Renk;sekme|0;secilenler|yok;liste|ilk;grup|yeni-sonra,Devam edilecekler;bekle|700;yaz|İşler\n;bekle|700;liste|klasor;cek|{c}.bmp;surukle|100,250,100,180;bekle|900;liste|icinde;cek|{c}-icinde.bmp;"
        "grup|kapali,Devam edilecekler;bekle|60;kare|{c}-ara.bmp;liste|kapanirken;bekle|700;liste|kapali;cek|{c}-kapali.bmp;grup|kapali,Devam edilecekler;bekle|700;liste|acik;grup|sonra,İşler;bekle|600;liste|disarida",
        ["liste ilk: Devam edilecekler | 3", "liste klasor: İşler | boş", "liste icinde: İşler | 1", "| kapanıyor", "liste kapali: Devam edilecekler | 3", "liste acik: İşler | 1"]),
    # Hareketler: sekme, klasör, sohbet, not ve menü geçişlerinin ortası çekilir; açılıp kapanan klasör listeyi bozmaz
    "hareket": (None, "bekle|900;tikla|100,103;bekle|700;yaz|İşler\n;bekle|700;surukle|100,216,100,145;bekle|600;surukle|100,250,100,180;bekle|600;liste|dolu;tikla|60,145;bekle|700;liste|kapali;cek|{c}-kapali.bmp;tikla|60,145;kare|{c}-klasor0.bmp;bekle|50;kare|{c}-klasor1.bmp;liste|acik;cek|{c}-acik.bmp;"
        "tikla|184,29;kare|{c}-sekme0.bmp;bekle|50;kare|{c}-sekme1.bmp;cek|{c}-sekme.bmp;tikla|148,29;bekle|700;satir|Renk;kare|{c}-sohbet0.bmp;bekle|50;kare|{c}-sohbet1.bmp;cek|{c}-sohbet.bmp;sagtik|100,284;kare|{c}-menu0.bmp;bekle|40;kare|{c}-menu1.bmp;cek|{c}-menu.bmp;tikla|700,300;bekle|400;gonder|Start-Sleep 5;kare|{c}-gonder0.bmp;bekle|50;kare|{c}-gonder1.bmp;cek|{c}-gonder.bmp;notlar|;kare|{c}-not0.bmp;bekle|50;kare|{c}-not1.bmp;cek|{c}-not.bmp",
        ["liste dolu: İşler | 2", "liste kapali: İşler | 2", "liste acik: Dal işi | şimdi | klasörde"]),
    # Ana ekrandaki iş sohbet sekmesinde açılır, hafıza sohbeti yerinde kalır
    "isler": (None, "bekle|900;icarus|1;bekle|900;isler|ilk;cek|{c}.bmp;boy|1640x900;bekle|300;cek|{c}-genis.bmp;boy|820x600;bekle|300;cek|{c}-dar.bmp;boy|1240x820;is|Biten;bekle|900;dok|;liste|son",
        ["is ilk: Fan ayarı | Seni bekliyor: Eğriye karar ver.", "is ilk: Biten", "ben | Fan neden dönüyor?", "liste son: Biten"]),
    # Ekler: resim önizlemesiyle, öteki dosya adıyla görünür; gönderilen resim konuşmada durur
    "resim": (None, "bekle|900;ek|{r}/genis.png;ek|{r}/dik.jpg;ek|{r}/uzun adlı bir rapor, satıra sığmaz 2026.pdf;bekle|900;cek|{c}.bmp;sec|klasor,;gonder|" + soz("gördüm").replace(";", "") + ";bekle|3500;dok|;cek|{c}-son.bmp;ek|{r}/genis.png;bekle|700;cek|{c}-tek.bmp;gonder|" + soz("yine").replace(";", "") + ";bekle|3500;cek|{c}-tekson.bmp;icarus|1;ek|{r}/dik.jpg;bekle|700;cek|{c}-icarus.bmp",
        ["| uzun_adlı_bir_rapor__satıra_sığmaz_2026.pdf", "alt | "]),
    "yeni": (None, "bekle|900;cek|{c}.bmp;sec|klasor,;gonder|" + soz("ilk yanıt").replace(";", "") + ";bekle|3500;dok|;cek|{c}-son.bmp", ["ben | ", "alt | "]),
}


def tohum(ev):
    an = int(time.time() * 1000); saat = 3600_000
    k = lambda a, b: {"an": an, "pencereler": [{"ad": "5 saat", "yuzde": a, "sifirlanma": an + 2 * saat + 600_000}, {"ad": "Hafta", "yuzde": b, "sifirlanma": an + 100 * saat}]}
    mo = lambda i, ad, *e: {"id": i, "ad": ad, "aciklama": "", "eforlar": list(e), "varsayilan_efor": "", "varsayilan": not i, "eski": False}
    e = ("low", "medium", "high", "xhigh", "max")
    for ad, v in {"ayarlar": {"hesaplar": [{"id": "abc-1", "ad": "Masaüstü"}]}, "kota": {"claude": k(6, 34), "claude:abc-1": k(81, 52), "codex": k(70, 11), "antigravity": k(7, 93)},
                  "modeller": {"claude": {"an": an, "liste": [mo("", "Varsayılan (Opus 5.6)", *e), mo("opus", "Opus 5.6", *e), mo("fable", "Fable 5.2", *e), mo("sonnet", "Sonnet 5.6", *e), mo("haiku", "Haiku 5.5", *e[:3])]},
                               "codex": {"an": an, "liste": [mo("gpt-a", "GPT-6.3-Astra", *e), mo("gpt-l", "GPT-5.6-Luna", *e[:4])]}, "antigravity": {"an": an, "liste": [mo("gemini-helium", "Gemini Helium", *e[:3])]}, "opencode": {"an": an, "liste": [{**mo("y/hizli", "Qwen4 Hızlı"), "aciklama": "bu bilgisayarda"}, {**mo("opencode/deepseek-x", "DeepSeek V4.1 Flash Free"), "aciklama": "bulutta"}]}}}.items():
        json.dump(v, open(os.path.join(ev, ad + ".json"), "w", encoding="utf-8"))


def yonetim_kur(mo, ev, soruyor):
    """Biri soru soran, ikisi aynı projede üç sohbet; döndürdüğü mesaj sahte yöneticiye dalı birleştirmeyi sordurur."""
    p = os.path.join(ev, "Proje"); os.mkdir(p); g = lambda *a: subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@t", "-C", p, *a], check=True, capture_output=True)
    g("init", "-q", "-b", "ana"); open(os.path.join(p, "a.txt"), "w").write("1\n"); g("add", "."); g("commit", "-qm", "ilk")
    ac = lambda ad, metin, bekle, **k: (s := mo.iste("gonder", metin=metin, saglayici="sahte", izin="max", **k)["sonuc"]["sohbet"], mo.bekle(bekle, s, 40), mo.iste("duzenle", sohbet=s, ad=ad))[0]
    renk = ac("Renk işi", soz("x") + SON, "bitti", klasor=p)
    dal = ac("Dal işi", soz("Gecikme **41 ms**'den 12 ms'ye indi, 18 test geçti") + SON, "bitti", klasor=p); gece = ac("Gece işi", soz("Tamam") + SON, "bitti")
    if soruyor:
        mo.iste("duzenle", sohbet=gece, grup=mo.iste("grup_yaz", ad="Gece")["sonuc"]["id"])
        mo.iste("gonder", sohbet=renk, metin=SENARYO["soru"][0]); mo.bekle("soru", renk, 40)
    arac = {"type": "control_request", "request_id": "m1", "request": {"subtype": "mcp_message", "server_name": "yonetim", "message": {"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {"name": "birlestirme_sor", "arguments": {"sohbet": dal, "ozet": "Denendi"}}}}}
    return (AC + f"$k=(Get-ChildItem '{ev}' -Directory -Filter 'Proje-*').FullName;Set-Content $k/b.txt yeni;git -C $k add .;git -C $k -c user.name=t -c user.email=t@t commit -qm is;" + yaz(arac)
            + "do{$l=[Console]::In.ReadLine()}while($l -notmatch 'mcp_response');" + soz("Dal işi bitti, ana dala almayı sana bırakıyorum.") + SON).replace(";", "\n")


def dene(ad):
    hazirlik, adimlar, aranan = SENARYO[ad]
    ev = tempfile.mkdtemp(prefix="sohbet-arayuz-"); klasor = os.path.join(ev, "Dock"); os.mkdir(klasor)
    if ad in ("menu", "efor", "icarus", "resim", "isler", "gecis", "modeller", "hafiza", "giris"): tohum(ev)
    if ad == "resim":
        ciz = "Add-Type -A System.Drawing;foreach($x in @('genis.png',1015,615),@('dik.jpg',500,1100)){$b=New-Object Drawing.Bitmap $x[1],$x[2];$g=[Drawing.Graphics]::FromImage($b);$g.Clear('SteelBlue');$g.FillEllipse([Drawing.Brushes]::Gold,50,50,300,300);$g.Dispose();$b.Save((Join-Path $env:R $x[0]),$(if($x[0] -like '*.png'){[Drawing.Imaging.ImageFormat]::Png}else{[Drawing.Imaging.ImageFormat]::Jpeg}))}"
        subprocess.run(["powershell", "-NoProfile", "-Command", ciz], env={**os.environ, "R": ev}, check=True)
        open(os.path.join(ev, "uzun adlı bir rapor, satıra sığmaz 2026.pdf"), "w").write("x")
    if ad == "giris":
        an = int(time.time() * 1000); y = os.path.join(ev, "kota.json"); v = json.load(open(y, encoding="utf-8"))
        v["codex"] = {"pencereler": [], "an": an, "giris": False, "bekliyor": False}; v["antigravity"] = {"pencereler": [], "an": an, "kurulu": False}; json.dump(v, open(y, "w", encoding="utf-8"))
        y = os.path.join(ev, "modeller.json"); v = json.load(open(y, encoding="utf-8")); v["codex"]["liste"] = []; v["antigravity"]["liste"] = []; json.dump(v, open(y, "w", encoding="utf-8"))
    ic = m.Icarus(ev) if ad in ("devam", "icarus", "isler", "hafiza", "bolum", "dil") else None
    mo = m.Motor(ev, **({"ICARUS_HOME": ic.ev} if ic else {})); c = os.path.join(CIKTI, ad)
    try:
        s = mo.iste("gonder", metin=hazirlik or soz("a") + SON, saglayici="sahte", izin="auto", klasor=klasor)["sonuc"]["sohbet"]
        mo.iste("duzenle", sohbet=s, ad="Simge aralığını düzelt")
        mo.bekle({"izin": "soru", "soru": "soru", "sira": "metin", "araya": "metin", "enter": "metin", "hemen": "metin", "arka": "arka"}.get(ad, "bitti"), s, 40)
        if ad == "gecis":
            for a, e in (("Bir", "low"), ("İki", "medium")): mo.iste("yonetim_yaz", ad=a, saglayici="claude", model="opus", efor=e)
        if ad in ("yonetim", "klasor", "tasima", "hareket"): adimlar = adimlar.replace("{yonetici}", yonetim_kur(mo, ev, ad == "yonetim"))
        if ad == "kota":
            renk = mo.iste("gonder", metin=soz("x") + SON, saglayici="sahte", izin="max")["sonuc"]["sohbet"]; mo.bekle("bitti", renk, 40); mo.iste("duzenle", sohbet=renk, ad="Renk işi")
            sef = mo.iste("yonetim_yaz", ad="Şef", saglayici="sahte", izin="max", uyeler=[renk])["sonuc"]["bilgi"]["id"]; an = int(time.time()) + 13
            for x in (renk, sef):
                mo.iste("gonder", sohbet=x, metin=AC + yaz({"type": "rate_limit_event", "rate_limit_info": {"unifiedWindows": {"five_hour": {"utilization": 1.0, "resetsAt": an}}}}) + yaz({"type": "result", "is_error": True, "result": "You've hit your 5-hour limit"})); mo.bekle("bitti", x, 40)
            aranan = [a.replace("{saat}", time.strftime("%H:%M", time.localtime(an))) for a in aranan]
        r = subprocess.run([EXE], env={**os.environ, "SOHBET_EV": ev, "SLINT_BACKEND": "headless", "SOHBET_DENEME_ADIM": "boy|1240x820;" + adimlar.replace("{c}", c).replace("{r}", ev)}, capture_output=True, text=True, encoding="utf-8", timeout=60)
        eksik = [a for a in aranan if a not in r.stdout]
        if ad == "devam" and "liste son: Kurulum" in r.stdout: eksik.append("Kurulum listeden çıkmadı")
        if ad == "notlar" and [n["metin"] for n in mo.iste("notlar")["sonuc"]] != ["SONİkinci not\nuzun satır"]: eksik.append(str(mo.iste("notlar")))
        cikan = lambda a: [x.split(": ", 1)[1].split(" | ")[0] for x in r.stdout.splitlines() if x.startswith("liste " + a + ":")]
        if ad == "klasor" and (cikan("ust")[0] != "Akşam" or "Akşam" in cikan("sil") or "Renk işi" not in cikan("sil")): eksik.append(f"klasör sırası {cikan('ust')} {cikan('sil')}")
        if ad == "hafiza" and any(x in r.stdout for x in ("kayit eklegeri: Deniz", "kayit arsiv: Yeni tasarımı", "kayit tur: Projelerin", "[[2026")): eksik.append("geri alınmadı ya da süzülmedi")
        if ad == "kota" and ("sonra: Renk işi | Kota" in r.stdout or "kotası doldu" in r.stdout.split("yonetim sonra")[-1]): eksik.append("kendiliğinden sürmedi")
        if ad == "yonetim":
            if not os.path.isfile(os.path.join(ev, "Proje", "b.txt")): eksik.append("dal birleşmedi")
            if any(x.startswith(("bekleyen son", "uye kayit: Gece")) for x in r.stdout.splitlines()): eksik.append("bekleyen ya da çıkarılan üye duruyor")
            if len(cikan("sohbet")) < 4 or "Yöneticiler" in cikan("sohbet") or mo.iste("ayar")["sonuc"]["en_cok_is"] != 0: eksik.append("sekme ya da sınır")
        return ad, not eksik and r.returncode == 0, f"eksik: {eksik}\nkod {r.returncode}\n{r.stdout[-3500:]}\n{r.stderr[-1500:]}"
    finally:
        mo.surec.kill(); mo.surec.wait(); shutil.rmtree(ev, ignore_errors=True)


def gercek(ad):
    """Az da olsa kota harcar: model seçimi, izin sorusu, yanıt."""
    import glob
    ev = tempfile.mkdtemp(prefix="sohbet-arayuz-"); mo = m.Motor(ev); c = os.path.join(CIKTI, "gercek-" + ad)
    model = {"claude": "claude|haiku", "codex": "codex|gpt-5.6-luna", "antigravity": "antigravity|gemini-helium"}[ad]
    try:
        mo.iste("modeller"); time.sleep(9)
        adim = f"boy|1240x820;bekle|1200;tikla|440,730;bekle|400;cek|{c}-menu.bmp;tikla|1100,300;sec|model,{model};efor|0;sec|izin,{'auto' if ad == 'antigravity' else 'sor'};bekle|300;cek|{c}-bos.bmp;gonder|a.txt dosyası oluştur, içine x yaz. Sonra 'bitti' de.;bekle|22000;dok|;cek|{c}.bmp;" + ("" if ad == "antigravity" else "blok|izin,izin;") + f"bekle|14000;dok|;cek|{c}-son.bmp"
        r = subprocess.run([EXE], env={**os.environ, "SOHBET_EV": ev, "SLINT_BACKEND": "headless", "SOHBET_DENEME_ADIM": adim}, capture_output=True, text=True, encoding="utf-8", timeout=90)
        return ad, "1 dosya değişti" in r.stdout and r.returncode == 0, r.stdout[-3000:] + r.stderr[-1500:]
    finally:
        mo.surec.kill(); mo.surec.wait()
        iz = "".join(x if x.isascii() and x.isalnum() else "-" for x in os.path.join(os.path.realpath(ev), "calisma"))
        for y in glob.glob(os.path.expanduser(os.path.join("~", ".claude", "projects", iz + "*"))): shutil.rmtree(y, ignore_errors=True)
        shutil.rmtree(ev, ignore_errors=True)


if __name__ == "__main__":
    os.makedirs(CIKTI, exist_ok=True)
    with ThreadPoolExecutor(3) as h: sonuc = list(h.map(gercek, sys.argv[2:]) if sys.argv[1:2] == ["gercek"] else h.map(dene, sys.argv[1:] or SENARYO))
    for ad, iyi, ayrinti in sonuc: print(ad, "geçti" if iyi else "KALDI\n" + ayrinti)
    sys.exit(not all(s[1] for s in sonuc))
