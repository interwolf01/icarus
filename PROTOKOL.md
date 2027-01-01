# Motor ile arayüz arasındaki protokol (1)

Arayüz yalnız gösterir ve ister. Sohbetleri, sırayı, süreçleri ve dosyaları motor tutar. Arayüz istediği dilde yazılıp istendiği zaman değiştirilebilir.

## Bağlanma

1. `%LOCALAPPDATA%\Sohbet\baglanti.json` oku: `{"port", "anahtar", "pid"}`. (`SOHBET_EV` ortam değişkeni klasörü değiştirir.)
2. `127.0.0.1:port` adresine TCP ile bağlan. Olmuyorsa motor kapalıdır: `sohbet-motor.exe`yi penceresiz başlat, dosyanın yenilenmesini bekle, yeniden dene. İkinci motor kendiliğinden kapanır.
3. İlk satır: `{"anahtar":"…"}`. Yanlışsa bağlantı kapanır. Motorun çalıştırdığı yapay zekâların içinden gelen bağlantı da reddedilir. Bir iş tam başlarken bağlanan arayüz de reddedilebilir; kısa bekleyip yeniden dene.
4. Sonrası iki yönde de satır başına bir JSON, UTF-8.

Bağlantı koparsa: yeniden bağlan, `listele` ve açık sohbet için `oku` gönder. Motor, okumayı geciktiren arayüzün bağlantısını düşürür. Bağlı arayüz ve iş yoksa motor 60 saniye sonra kapanır.

## İstekler

`{"no": 7, "is": "listele"}` → `{"no": 7, "sonuc": …}` ya da `{"no": 7, "hata": "Türkçe açıklama"}`. `no` arayüzün verdiği numaradır.

| is | alanlar | sonuç |
|---|---|---|
| `listele` | | sohbet bilgileri, en yeni önce |
| `oku` | `sohbet`, `adet` (50), `once` | `{bilgi, kayitlar, once, canli, sira}`. `sira`: bekleyen mesajlar `[{id, metin, ekler, durdurur}]` (`sirada` eski, yalnız metin). Daha eskisi için dönen `once` değerini geri gönder; 0 ise başa gelindi |
| `gonder` | `metin`, `sohbet` (yoksa yeni sohbet), `saglayici`, `model`, `efor`, `izin`, `klasor`, `eklentiler`, `ekler`, `araya` | `{sohbet, durum}`. Verilmeyen seçim sohbetin son hâlinden gelir |
| `yanitla` | `sohbet`, `soru` (id), `karar` (`izin`, `hep`, `ret`), `cevaplar`, `mesaj` | `true`. Soru artık beklemiyorsa hata |
| `sira_duzenle` | `sohbet`, `id`, `metin` | yeni `sira`. `metin` yoksa mesaj silinir |
| `degisiklik` | `sohbet`, `nokta`, `yol` | `{metin, kesildi}`: git biçiminde fark. `yol` yoksa bütün dosyalar |
| `geri_al` | `sohbet`, `nokta`, `yollar`, `zorla` | `geri` kaydı. `yollar` yoksa hepsi |
| `modeller` | `yenile` | `{claude: {liste, an}, codex: …, antigravity: …, opencode: …}`. Bilineni hemen verir, eskiyse arkada yeniler ve `modeller` olayı yollar |
| `kota` | | `{claude: {pencereler, an}, …}`. Son bilinen. İki dakikadan eskiyse (ya da `yenile: true`) arkada, kota harcamadan sorulur ve `kota` olayı gelir. Ek Claude hesabının anahtarı `claude:<hesap>`; giriş yapılmamışsa `giris: false`, program yoksa `kurulu: false` |
| `hesap_ekle` | | yeni Claude hesabının kimliği; tarayıcıda giriş sayfası açılır, bitince o hesabın `giris` ve `kota` olayı gelir. Girişi yarım hesap varsa yenisi açılmaz, onunki yeniden başlar |
| `hesap_giris` | `hesap`, `saglayici?` | tarayıcıda giriş açar; süren deneme kapanır. `hesap` boşsa terminaldeki hesap; `saglayici` `claude` (varsayılan), `codex`, `antigravity` |
| `hesap_sil` | `hesap` | giriş yapılmamış hesabı kaldırır, geçerli ayarları döner |
| `sira_hemen` | `sohbet`, `id` | sıradaki mesajı hemen gönderir, `{durum}`. `araya`: süren işe girdi. `basladi`: iş durdu, bu mesaj başlıyor (Gemini, ekli mesaj ya da seçimi değişen; `durdurur: true`). `basta`: şu an başlayamadı, ilk sıraya geçti |
| `durdur` | `sohbet`, `hepsi` | `{durdu, siradan_cikan}`; sıradaki mesajları da siler. Yöneticide yönetimi de duraklatır; `hepsi: true` yönettiklerini de durdurur |
| `yonetim_yaz` | `sohbet`, `ad`, `saglayici`, `model`, `efor`, `izin`, `uyeler`, `gruplar`, `cevap`, `kural`, `yeni`, `tur_siniri`, `acik` | `{bilgi, uyari}`. `sohbet` yoksa yeni yönetici sohbet açılır. Ayrıntı "Yönetim"de |
| `dal_birlestir` | `sohbet`, `karar` (`bak`, `izin`, `ret`), `commit`, `mesaj` | `bak`: `{commit, degisen}`. `izin` kullanıcının gördüğü `commit`i ister, dal sonradan değiştiyse reddedilir. | Ayrı dalda çalışan sohbetin işini ana dala alır ya da reddeder. Olmazsa neden hata olarak gelir, ana dal değişmez |
| `duzenle` | `sohbet`, `ad`, `sabit`, `arsiv`, `sonra`, `grup` | yeni bilgi. `sonra`: "Devam edilecekler"de bekler. `grup`: klasörün `id`si, `""` klasörden çıkarır. `sohbet` yerine `sohbetler: [id]` verilirse hepsi birden değişir (`ad` hariç), yeni bilgilerin listesi döner |
| `gruplar` | | kullanıcının klasörleri `[{id, ad, sabit, kapali, sonra, notlar}]`. `notlar` (not kimlikleri) varsa not klasörüdür. Yalnız listedeki düzendir, dosyaların yeri değişmez |
| `grup_yaz` | `grup`, `ad`, `sabit`, `kapali`, `sonra`, `notlar` | klasör. Yenisi `notlar: true` ile not klasörü olur. `sonra`: "Devam edilecekler" bölümünün içinde durur. `grup` yoksa yenisi açılır. `kapali`: listede içi gizli |
| `grup_sil` | `grup` | `true`; içindeki sohbetler silinmez, klasörsüz kalır |
| `devamlar` | | `true`; liste `devamlar` olayıyla gelir, çünkü Icarus kapalıysa beklemek gerekir |
| `devam_al` | `konusma` | `{sohbet}`. Icarus'taki bir konuşmayı sözleriyle buraya alır (şu an süren alınmaz); ikinci kez istenirse aynı sohbet döner |
| `devam_cikar` | `konusma` | `true`; Icarus'ta beklemekten çıkarır, yeni liste olayla gelir |
| `hafiza` | | `true`; kayıtlar ve sorular `hafiza` olayıyla gelir |
| `hafiza_geri` | `sohbet`, `kayit` (yanıtın `an`ı), `sira` | `true`; o yanıttaki hafıza değişikliğini geri alır, `geri_alindi` olayı `{tur:"hafiza_geri", kayit, sira}` kaydını taşır. Yanıtı ötekilerden sonra gelebilir |
| `hafiza_yap` | `islem`: `{op, id, statement, kind}` | kişinin listede elle yaptığı değişiklik: `add`, `edit`, `archive`, `restore`, `approve`, `reject`, `confirm`. Dönen `{op, metin, eski, geri}`; hiçbir şey değişmediyse hata. Yeni liste olayla gelir |
| `hafiza_al` | `geri` | `true`; `hafiza_yap`ın döndürdüğü `geri` ile geri alır |
| `konular` | | Icarus'un konu sayfaları `[{title, updated, sessions, text}]` |
| `eski_ara` | `ara` | sözü geçen eski konuşmalar `[{id, ad, alt, an}]` |
| `eski_oku` | `konusma` | konuşmanın sözleri, kayıt biçiminde; buraya alınmaz. Bu beşinin yanıtı ötekilerden sonra gelebilir |
| `notlar` | | `[{id, metin, son}]`, en son yazılan önce |
| `not_yaz` | `not`, `metin` | `true`. `not` kimliğini arayüz verir (harf, rakam, `-`); yoksa yeni not açılır |
| `not_sil` | `not` | `true`; not Geri Dönüşüm Kutusu'na gider |
| `not_tasi` | `not`, `grup` | `true`; notu not klasörüne koyar, `grup` boşsa çıkarır |
| `sohbet_sil` | `sohbet` | `true`; sohbet, ekleri ve özel çalışma klasörü Geri Dönüşüm Kutusu'na gider, `silindi` olayı gelir. Çalışan ya da sıradaki sohbet silinmez |
| `cikti` | `sohbet`, `ad` | uzun adım çıktısının tamamı |
| `ayar` | `en_cok_is` (0: sınır yok), `bellek_siniri_mb`, `favoriler` ve `gizli` (menüden kapatılanlar; ikisi de `["claude|haiku"]`) | geçerli ayarlar ve `hesaplar: [{id, ad}]`. Değişince `ayar` olayı gelir |
| `durum` | | sürüm, çalışan sohbetler, sıradaki sayısı, ayarlar |
| `kapat` | `zorla` | iş varken `zorla: true` ister |

- `saglayici`: `claude`, `codex`, `antigravity` (ekranda Gemini), `opencode` (bu bilgisayardaki modeller ve DeepSeek; yalnız `oku` ve `max` izni, araya girme yok).
- `model`: boşsa sağlayıcının varsayılanı. Seçenekler `modeller` isteğinden gelir: `[{id, ad, aciklama, eforlar, varsayilan_efor, varsayilan, eski}]`. `eski` olanlar menüde geri planda durabilir.
- `efor`: modelin `eforlar` listesinden biri, boşsa varsayılan. `eforlar` boşsa efor seçimi gösterme. Sağlayıcı ya da model değişince motor eforu sıfırlar.
- `izin`: `oku` (dosya değiştirmez, komut çalıştırmaz; Gemini'de yok), `sor` (riskli adımda kullanıcıya sorar; Gemini'de yok), `auto` (riskli adımlar denetlenir), `max` (hiçbir adımda durmaz). Yeni sohbette verilmezse `oku`.
- `hesap`: ek Claude hesabı (`hesaplar` içindeki `id`), boşsa terminaldeki hesap. Değişince sohbet yeni oturumla, geçmişi yanında sürer.
- `eklentiler`: Codex'in bilgisayar kontrolü, tarayıcı ve belge eklentileri. Kapalıyken bellek yaklaşık onda bire iner. `oku` izninde her zaman kapalıdır.
- `ekler`: dosya yolları (en çok 20, her biri 100 MB). Motor kopyalar; asıl dosya sonradan değişse de sorun olmaz.
- `klasor`: yeni sohbette verilmezse sohbete özel boş klasör açılır. Aynı klasöre yazan iki iş aynı anda çalışmaz, ikincisi `sirada` bekler; `oku` izinliler beklemez.
- `araya: true`: çalışan yanıta mesaj sokar, dönen `durum` `araya` olur. İş yoksa, ek varsa, Gemini'yse ya da seçimler (model, izin...) süren işinkinden farklıysa mesaj normal sıraya girer. Program almadan yanıt biterse motor mesajı kendisi sıranın başına koyar. Claude yalnız arka plan işini bekliyorsa (`calisiyor` sürer) seçimleri değişmeyen mesaj `araya` verilmese de araya girer.

## Sorular

Sohbetin durumu `soruyor` olur, `soru` olayı gelir, `oku` içindeki `canli.sorular` da taşır. Yanıtlanana dek iş bekler; `durdur` da kapatır. Aynı anda birden çok soru olabilir.
- `{"id","tur":"izin","baslik","ayrinti"}`: `baslik` ne için, `ayrinti` onaylanacak isteğin tamamı (uzun olabilir; kaydırılabilir göster, kısaltırsan kullanıcı tamamını görmeden onay verdirme). İkisinden biri boş olabilir. Yanıt `karar`: `izin` (bir kez), `hep` (bu yanıt boyunca benzerlerini sorma), `ret` (`mesaj` ile neden yazılabilir).
- `{"id","tur":"soru","sorular":[{"id","soru","baslik","coklu","secenekler":[{"ad","aciklama"}]}]}`: yanıt `cevaplar`: `{"soru id": ["seçilen ad ya da kullanıcının kendi yazdığı"]}`. Geçmek için `karar: "ret"`.

`oku` izninde izin sorulmaz, motor reddeder; seçenekli soru yine gelebilir.

## Yönetim

Yönetici, `bilgi.yonetim` taşıyan bir sohbettir (Claude, Codex ya da Gemini; Gemini `auto` ya da `max` izin ister); `oku`, `gonder`, `durdur` onda da aynıdır. Yönettiği sohbetler sıradan sohbet olarak kalır, kullanıcı onlara her an yazabilir.
- `yonetim`: `{uyeler: [sohbet], gruplar: [klasör], cevap, kural, yeni, tur_siniri, acik, neden}`. Seçilen klasöre sonradan giren sohbet de yönetilir. Çözülmüş liste `bilgi.yonetilen`dedir.
- `cevap`: sohbetlerin seçenekli sorularını kim cevaplar: `bana` (kullanıcı), `basit` (kolayları yönetici, varsayılan), `hepsi` (yönetici). `kural`: kullanıcının kendi cümlesi. İzin soruları her durumda kullanıcıya kalır. Soru kimde olursa olsun kullanıcı `yanitla` ile cevaplayabilir; ilk cevap geçerlidir.
- `yeni`: yönetici yeni sohbet açabilir mi (varsayılan `false`).
- `tur_siniri`: kullanıcı yazmadan kaç kez kendiliğinden sürsün (100; 0 sınırsız). Dolunca `acik: false` olur, `neden` ekranda gösterilir; yöneticiye yazınca sürer.
- Yöneticiye motorun yazdığı haberler `[Yönetim]` ile, yöneticinin sohbetlere yazdıkları `[Yönetici]` ile başlar (ilk satır). Arayüz bunları kullanıcının sözünden ayırarak göstermeli.
- Aynı git projesine yazan üyelerin ilki yerinde kalır, ötekiler projenin yanındaki kendi klasörüne ve dalına geçer: `bilgi.dal` = `{ad, ana, kok, yer, asil, sor?, commit?, degisen?}`, `klasor` da değişir. `uyari` geçirilemeyenleri söyler. Arayüz `gonder`de eski `klasor`u yollarsa sohbet dalından çıkar; `sohbet` olayındaki yeni değeri kullan.
- `bilgi.kota_bekle`: yöneticinin ya da yönetilen sohbetin kotası doldu; bu anda (ms) `[Yönetim]` mesajıyla kendiliğinden sürer. Durdurunca ya da kullanıcı yazınca kalkar; vakti geldiğinde yöneticisi açık değilse sürmez. Motor kapanırsa unutulur; beklerken arayüz kapansa da motor kapanmaz.
- Soruda `yalniz_kullanici: true` varsa araç onayıdır, yönetici cevaplayamaz.
- `dal.sor` varsa yönetici birleştirmeyi soruyordur (metni özet, `degisen` dosya listesi): ekranda göster, `dal.commit`i geri yolla, kullanıcının kararını `dal_birlestir` ile yolla.

## Sohbet bilgisi

`{id, ad, saglayici, model, efor, izin, klasor, eklentiler, sabit, arsiv, sonra, grup, acildi, son, durum}`. Zamanlar 1970'ten beri milisaniye. `durum`: `bos`, `sirada`, `calisiyor`, `soruyor`. `doluluk` varsa `{dolu, sinir}` token: sohbetin ne kadarı dolu (Gemini vermez).

## Kayıtlar

- `{"tur":"ben","metin","ekler","an"}`
- `{"tur":"yanit","saglayici","model","parcalar","sure_ms","bellek_mb","girdi","cikti","an","hata"?,"degisen"?}`. `girdi` ve `cikti` token sayısıdır. `hata` varsa kullanıcıya gösterilir; parçalar yine geçerlidir.
  - `degisen`: `{nokta, dosyalar: [{yol, tur, ek, sil}], atlanan, neden?}`. `tur`: `yeni`, `silindi`, `degisti`; `ek`/`sil` satır sayısı. `nokta`, `degisiklik` ve `geri_al` için gerekir. `neden` varsa bu yanıt geri alınamaz, sebebi yazar. `atlanan`: 20 MB üstü ya da kilitli olduğu için korunmayanlar. `.gitignore` içindekiler hiç izlenmez.
- `{"tur":"geri","nokta","geri_alinan","degisen":[…],"an"}`: geri alma. Kendisi de `nokta` taşır, yani geri alma da geri alınabilir. Dosyalar sonradan değiştiyse `geri_al` hata verir; kullanıcı yine de isterse `zorla: true`.

Parçalar sıralıdır:
- `{"kind":"text","text"}`: Markdown.
- `{"kind":"tool","id","title","status","detail","cikti"?,"parent"?,"agent"?}`: araç adımı.
  - `status`: `running`, `done`, `error`.
  - `title`: `Read C:\a.rs`, `$ git status`, `web: sorgu`, `dosya değişikliği: a, b` gibi ham başlık.
  - `detail`: çıktının ilk 2000 harfi. `cikti` varsa tamamı `cikti` isteğiyle gelir (`ad` = bu değer).
  - `agent` varsa adım bir alt ajandır; `parent`, onu açan adımın `id`si.

- `{"kind":"araya","text"}`: kullanıcının yanıt sürerken araya soktuğu mesaj.

## Olaylar

Numarasız gelir, bağlı bütün arayüzlere gider:
- `{"olay":"sohbet","sohbet","bilgi"}`: bilgi ya da durum değişti (yeni sohbet dahil).
- `{"olay":"basladi","sohbet","metin","ekler"}`: sıradaki mesaj işlenmeye başladı, `ben` kaydı eklendi.
- `{"olay":"metin","sohbet","ek"}`: son parça metinse sonuna ekle, değilse yeni metin parçası aç.
- `{"olay":"adim","sohbet","adim"}`: aynı `id` varsa boş olmayan alanlarını güncelle, yoksa yeni parça.
- `{"olay":"bitti","sohbet","kayit"}`: yanıtın son hâli; birikeni bununla değiştir. Bekleyen sorular da kapanır.
- `{"olay":"soru","sohbet","soru"}` ve `{"olay":"soru_bitti","sohbet","soru":id}`.
- `{"olay":"arka","sohbet","sayi"}`: `sayi` 0'dan büyükse yanıt tamam, yalnız arka plandaki işler bekleniyor ("yazıyor" gösterme); 0 ise yeniden çalışıyor.
- `{"olay":"araya","sohbet","metin"}`: yeni `araya` parçası ekle.
- `{"olay":"geri_alindi","sohbet","kayit"}`: `geri` kaydı eklendi.
- `{"olay":"silindi","sohbet"}`: sohbet silindi.
- `{"olay":"gruplar","liste"}`: klasörler değişti.
- `{"olay":"modeller","saglayici","liste"}` ve `{"olay":"kota","saglayici","kota"}`. Kota: `{pencereler: [{ad, yuzde, sifirlanma}], an}`; `yuzde` kullanılan kısımdır, `sifirlanma` bilinmiyorsa null.
- `{"olay":"giris","saglayici","hesap","durum"}`: `oldu`, `ayni` (terminaldeki hesabın aynısı), `olmadi`. Giriş beklerken o hesabın kotasında `bekliyor: true` olur.
- `{"olay":"devamlar","liste":[{id, ad, son, saglayici, klasor}],"isler":[{id, ad, an, durum, alt, sohbet}],"hata"}`: `liste` Icarus'ta bekleyen, henüz buraya alınmamış konuşmalar. `isler` Icarus'un bütün konuşmaları, en yeni önce; `durum` 0 kullanıcıyı bekliyor, 1 yarım, 2 bitti, 3 özetlenmedi; `sohbet` buradaki karşılığı ya da null. Icarus'a ulaşılamazsa `isler` null'dır. `hata` yalnız `devam_cikar` başarısızsa doludur.
- `{"olay":"hafiza","aktif":[{id, metin, tur, acildi, guncel, proje, alinti, konusma, bekliyor}],"sorular":[…],"hata"}`: Icarus'un kayıtları ve soruları. `hata` doluysa listeler yoktur.

Masaüstü bildirimi arayüzün işidir: pencere önde değilken `bitti` ya da `soru` gelirse göster.

`oku` içindeki `canli` (`{parcalar, sure_ms, sorular, arka}` ya da null; `arka` yukarıdaki `sayi`), süren yanıtın o ana kadarkidir; sonraki olaylar onun üstüne eklenir.

Metin olayları çok sık gelir. Her birinde çizme, 30-50 ms biriktir.

## Hafıza sohbeti

Yeni sohbette `gonder`e `hafiza: true` verilir; bilgide `hafiza` kalır, klasörü hep kendine özeldir. Her mesajda isteğe bağlı `hakkinda` (konuşulan kaydın kimliği) ve `soru` (ekranda Icarus'un sorduğu söz; "ben" kaydına ve `basladi` olayına da yazılır).

Motor kayıtları mesajın önüne gizlice ekler, yanıtın sonundaki ```` ```hafiza ```` bölümünü ayıklayıp Icarus'a uygular. Akan parçalarda bölüm görünebilir, arayüz gizler. Yanıt kaydına `hafiza: [{op, metin, eski, geri}]` ve yapılamayan varsa `hafiza_olmayan` yazılır; op: edit, archive, restore, approve, reject, confirm, add. Hatayla biten yanıttan ve `[Yönetici]`/`[Yönetim]` mesajıyla başlayan turdan hiçbir şey uygulanmaz. Bölüm yalnız yanıtın en sonunda geçerlidir; yönetici bu sohbetlerin sorularını cevaplayamaz.
