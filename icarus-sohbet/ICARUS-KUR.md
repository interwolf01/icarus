# Icarus kurulum notu (yapay zekâ için)

Bu dosyayı bir insan sana verdiyse isteği şudur: **bu bilgisayara Icarus'u kur.** Aşağıdaki sırayla ilerle, her adımın sonucunu kendin denetle. Kullanıcıya Türkçe ve sade yaz; yalnız "SOR" yazan yerlerde soru sor.

Icarus iki parçadır:
- **Icarus uygulaması**: Claude Code, Codex, Gemini ve OpenCode'u tek pencerede toplayan Windows uygulaması.
- **Hafıza motoru**: konuşmalardan kalıcı bilgileri çıkarıp bütün yapay zekâlara hatırlatan, bilgisayarda çalışan Python programı. Kayıtlar bilgisayardan çıkmaz; yalnız seçilen düzenleyici model konuşma metnini görür.

## Kurallar
- Kullanıcının var olan dosyasının üstüne yazma. Ayar dosyasını değiştirmeden önce yanına yedeğini al, yalnız `icarus` bölümünü ekle.
- `%USERPROFILE%\Documents\SecondBrain` zaten varsa ve içinde `icarus\__init__.py` yoksa dur, SOR: klasör başka bir şeye ait olabilir.
- Hafıza motoru zaten kuruluysa yeniden kurma: `python -m icarus doctor --offline` ile bak, eksik olanı tamamla.
- Yönetici yetkisi gerekmez. Windows güvenliğini kapatma.

## 1. Gerekenler
- Windows 10/11 (64 bit, 2013 sonrası işlemci) ve Python 3.11 ya da yenisi: `python --version`. Yoksa `winget install --id Python.Python.3.12 --scope user`, sonra yeni terminal aç. `python` ve `pythonw` PATH'te olmalı; `Get-Command python` sonucu `WindowsApps` altındaysa o gerçek Python değildir. Ek Python paketi gerekmez.
- Şunlardan en az biri kurulu ve girişi yapılmış olmalı: Claude Code (`claude`), Codex (`codex`), Antigravity (`agy`), OpenCode (`opencode`).

## 2. İndir ve doğrula
Uygulama zaten kuruluysa ve bu dosyanın yanında `Sohbet.exe` duruyorsa yine de indir; hafıza motoru paketin içindedir.

```powershell
$kok = 'https://gitlab.com/interwolf/icarus/-/raw/yayin/icarus-sohbet'
# Açılmazsa: https://raw.githubusercontent.com/interwolf01/icarus/yayin/icarus-sohbet
$yer = Join-Path $env:TEMP "icarus-kur-$(Get-Random)"; New-Item -ItemType Directory $yer | Out-Null
curl.exe -sfL "$kok/surum.txt" -o "$yer\surum.txt"
$ad, $surum, $ozet, $boy = (Get-Content "$yer\surum.txt" -TotalCount 1) -split ' '
curl.exe -fL "$kok/$ad-$surum.zip" -o "$yer\paket.zip"
if ((Get-FileHash "$yer\paket.zip" -Algorithm SHA256).Hash -ne $ozet) { throw 'İnen dosya bozuk, kurma' }
Expand-Archive "$yer\paket.zip" "$yer\paket"
```

## 3. Uygulamayı koy
Uygulama açıksa önce kullanıcı kapatsın.

```powershell
$uyg = "$env:LOCALAPPDATA\Programs\Icarus"; New-Item -ItemType Directory -Force $uyg | Out-Null
Copy-Item "$yer\paket\Sohbet.exe", "$yer\paket\sohbet-motor.exe", "$yer\paket\ICARUS-KUR.md" $uyg -Force
$k = (New-Object -ComObject WScript.Shell).CreateShortcut("$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Icarus.lnk")
$k.TargetPath = "$uyg\Sohbet.exe"; $k.WorkingDirectory = $uyg; $k.Save()
```

Windows SmartScreen uyarırsa sebebi exe'nin satın alınmış sertifikası olmamasıdır; kullanıcıya söyle, kararı o versin.

## 4. Hafıza motorunu koy
Yeri değiştirme: uygulama hafızayı burada arar.

```powershell
$ev = "$env:USERPROFILE\Documents\SecondBrain"
if ((Test-Path $ev) -and !(Test-Path "$ev\icarus\__init__.py") -and (Get-ChildItem $ev -Force)) { throw 'Klasör dolu: kullanıcıya sor' }
if (Test-Path "$ev\icarus\__init__.py") { throw 'Hafıza motoru zaten kurulu: 6. adımdan denetle' }
New-Item -ItemType Directory -Force $ev | Out-Null
Copy-Item "$yer\paket\icarus-motoru\*" $ev -Recurse
```

## 5. Düzenleyici modeli seç
Düzenleyici model, biten konuşmaları arkada okuyup hafıza kaydı ve özet çıkarır. Kullanıcının **elinde olan** aboneliğe göre seç; birden çoğu varsa SOR (kotası en rahat olanı öner).

| Elinde olan | `extract_provider` | `extract_model` | Not |
|---|---|---|---|
| Antigravity (Gemini) | `antigravity` | `gemini-helium-medium` | Yapımcının kullandığı; `agy models` listesinde yoksa oradaki orta boy bir Gemini'yi yaz |
| Codex (ChatGPT) | `chatgpt` | `gpt-6-luna` | Listede yoksa hesabındaki en küçük modeli yaz |
| Claude Code | `claude` | `haiku` | Claude kotasından yer |
| Hiçbiri, güçlü ekran kartı var | `local` | boş | Ücretsiz. Ollama ve `gemma3:12b` ister (~8 GB). İsabeti düşüktür, bulduklarını kullanıcının onayına bırakır |

`%USERPROFILE%\Documents\SecondBrain\icarus.config.json` dosyasını UTF-8 yaz:

```json
{
  "ingest_mode": "auto",
  "llm": { "extract_provider": "antigravity", "extract_model": "gemini-helium-medium" },
  "embedding": { "enabled": false }
}
```

- **Anlamca arama (isteğe bağlı, önerilir):** farklı kelimeyle sorulanı da bulur. Ollama kur (`winget install Ollama.Ollama`), `ollama pull embeddinggemma` çalıştır (~600 MB), sonra `"enabled": true` yap. Yoksa kelime araması çalışır.
- **Yedek (isteğe bağlı):** `"backup": { "folder": "D:\\Icarus Yedek" }` günde bir tam kopya alır; uygulamadaki sohbetler de içindedir (`SecondBrain\sohbetler`). Klasörü SOR.

## 6. Bağla, başlat, denetle

```powershell
Set-Location "$env:USERPROFILE\Documents\SecondBrain"
python -m icarus install            # Claude Code ve Codex kancaları + oturum açılışında başlatma
Start-Process pythonw -ArgumentList '-m','icarus','serve' -WorkingDirectory $PWD
python -m icarus doctor --offline
```

`install` değiştirdiği dosyaların eskisini `rollback\` altına koyar. Codex kullanılıyorsa: Codex ilk açılışta yeni kancaları sorar, kullanıcı bir kez güvenilir işaretlemeli (`/hooks`).

Hafızada arama aracını (MCP) yalnız kurulu programlara ekle. `PY` = `(Get-Command python).Source`, `MCP` = `%USERPROFILE%\Documents\SecondBrain\icarus_mcp.py`; ikisini de tam yol olarak yaz.

- **Claude Code:** `claude mcp add --scope user icarus -- PY MCP`
- **Codex:** `codex mcp add icarus -- PY MCP`
- **OpenCode:** `%USERPROFILE%\.config\opencode\opencode.json` içinde `"mcp"` altına, dosyadaki öteki sunucularla aynı düzende: `"icarus": { "type": "local", "command": ["PY", "MCP"] }`
- **Antigravity:** `%USERPROFILE%\.gemini\config\mcp_config.json` içinde `"mcpServers"` altına: `"icarus": { "command": "PY", "args": ["MCP"] }`

JSON'da ters bölüleri çiftle (`C:\\Users\\...`) ya da `/` kullan; yazdıktan sonra dosyanın hâlâ geçerli JSON olduğunu denetle.

**Eski konuşmalar (SOR):** `python -m icarus import-claude --all` ve `python -m icarus import-codex --all` geçmiş konuşmaları hafızaya alır. Düzenleyici model hepsini sırayla okuyacağı için kota harcar.

## 7. Bitti mi?
- `doctor --offline` satırlarında kurulu programlar için `HATA` yok (kurulu olmayan programın kanca satırı `HATA` verir, önemsizdir; yeni kurulumda `not dizini` de henüz not olmadığı için `HATA` verir).
- `Invoke-RestMethod http://127.0.0.1:8765/api/status` yanıt veriyor.
- Icarus'u aç: Icarus sekmesi hata göstermiyor, solda "Sürüm" satırında hafıza motorunun sürümü yazıyor.
- Yeni bir Claude ya da Codex konuşmasında `memory_search` aracı görünüyor.
- `$yer` geçici klasörünü sil. Kullanıcıya neyin kurulduğunu, hangi düzenleyici modeli seçtiğini ve neyin denenmediğini söyle.

## Güncelleme
Uygulama açılışta yeni sürüme bakar. Icarus sekmesinde solda "Yeni sürüm" görününce **Güncelle**'ye basmak yeter: uygulama ve hafıza motoru birlikte yenilenir. Kayıtlar, notlar ve ayarlar değişmez; açılmayan sürüm kendiliğinden geri alınır. Hafıza motorunun eskisi `SecondBrain\rollback\guncelleme-*` altında durur.

## Kaldırma
Kullanıcı isterse: kancalardaki `icarus_hook.py` satırlarını ve MCP'deki `icarus` kayıtlarını çıkar, Başlangıç klasöründeki `Icarus.lnk`i, `%LOCALAPPDATA%\Programs\Icarus`i ve Başlat menüsü kısayolunu sil. `%LOCALAPPDATA%\Sohbet` sohbetleri, `Documents\SecondBrain` hafızayı tutar: ikisini silmeden önce SOR.
