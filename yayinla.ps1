#Requires -Version 7
# Yeni sürüm yayınlar. Önce arayuz/Cargo.toml ve motor/Cargo.toml'daki version artırılıp commit'lenir, sonra: pwsh ./yayinla.ps1
# Paket: arayüz + arka plan motoru + Icarus hafıza motoru (yalnız commit'li program dosyaları) + ICARUS-KUR.md.
# Herkese açık `icarus` deposuna gider: paket `yayin` dalına, o sürümün kodu `main` dalına (.gitattributes'ta export-ignore olanlar girmez).
# -Dene: yüklemeden her şeyi hazırlar ve doğrular.
param([switch]$Dene, [string]$Not = 'Yeni sürüm')
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location $PSScriptRoot

$ad = 'icarus-sohbet'
$oku = { param($d) [regex]::Match((Get-Content $d -Raw), '(?m)^version = "(.+?)"').Groups[1].Value }
$surum = & $oku arayuz/Cargo.toml
if ($surum -ne (& $oku motor/Cargo.toml)) { throw 'Arayüz ile motorun sürümü aynı değil.' }
$gizli = "$env:USERPROFILE\.guncelleme-anahtarlari\$ad.pem"
$hafiza = "$env:USERPROFILE\Documents\SecondBrain"
$hafizaYol = 'icarus', 'icarus_hook.py', 'icarus_mcp.py'
if (git status --porcelain) { throw 'Kaydedilmemiş değişiklik var, önce commit yap.' }
if (git -C $hafiza status --porcelain --untracked-files=no -- $hafizaYol) { throw 'Hafıza motorunda kaydedilmemiş değişiklik var, önce commit yap.' }

$hedef = "$PSScriptRoot\target\yayin"
$depolar = [ordered]@{ GitLab = 'https://gitlab.com/interwolf/icarus'; GitHub = 'https://github.com/interwolf01/icarus' }
$acikDepolar = [ordered]@{}
if (-not $Dene) {
    foreach ($d in $depolar.GetEnumerator()) {
        # Hesapsız bakılır: depo herkese açık değilse uygulamalar da göremez
        $api = $d.Key -eq 'GitLab' ? 'https://gitlab.com/api/v4/projects/interwolf%2Ficarus' : 'https://api.github.com/repos/interwolf01/icarus'
        $kod = curl.exe -s -o NUL -w '%{http_code}' $api
        if ($kod -ne '200') { Write-Warning "$($d.Key): $($d.Value) herkese açık değil ya da yok ($kod), atlanıyor."; continue }
        $yer = "$hedef\icarus-$($d.Key)"
        if (Test-Path $yer) { Remove-Item $yer -Recurse -Force }
        git clone --quiet --depth 1 --no-single-branch --branch yayin "$($d.Value).git" $yer
        $eski = "$yer\$ad\surum.txt"
        if ((Test-Path $eski) -and [version]((Get-Content $eski -TotalCount 1) -split ' ')[1] -ge [version]$surum) { Write-Warning "$($d.Key): yayındaki sürüm $surum ya da daha yeni, atlanıyor."; continue }
        $acikDepolar[$d.Key] = $yer
    }
    if (!$acikDepolar.Count) { throw 'Yayınlanacak yer yok.' }
}

# RUSTFLAGS, .cargo/config.toml'daki target-cpu'yu ezer: aynısı burada da yazılı. Yol değiştirme: exe'de Windows kullanıcı adı kalmasın
$env:RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=k --remap-path-prefix=$PSScriptRoot=p -C target-cpu=x86-64-v3"
cargo build --release --locked --manifest-path motor/Cargo.toml --target-dir "$hedef\motor"
cargo build --release --locked --manifest-path arayuz/Cargo.toml --target-dir "$hedef\arayuz"
Remove-Item Env:RUSTFLAGS
cargo test --locked --manifest-path motor/Cargo.toml
cargo test --locked --manifest-path arayuz/Cargo.toml

$cikti = "$hedef\paket"; $ic = "$hedef\ic"; $kaynak = "$hedef\kaynak"
foreach ($k in $cikti, $ic, $kaynak) { if (Test-Path $k) { Remove-Item $k -Recurse -Force }; New-Item -ItemType Directory $k | Out-Null }
Copy-Item "$hedef\arayuz\release\sohbet-arayuz.exe" "$ic\Sohbet.exe"
Copy-Item "$hedef\motor\release\sohbet-motor.exe", ICARUS-KUR.md $ic
# git archive yalnız commit'li dosyayı verir: ayar, kayıt, not ve kural giremez
git -C $hafiza archive --format=zip -o "$hedef\hafiza.zip" HEAD $hafizaYol
Expand-Archive "$hedef\hafiza.zip" "$ic\icarus-motoru" -Force
git archive --format=zip -o "$hedef\kaynak.zip" HEAD
Expand-Archive "$hedef\kaynak.zip" $kaynak -Force

# Kullanıcı klasörünün adı Windows hesabınınkinden farklı olabilir. Hesap adı (interwolf) yayın adresinde zaten açık; yazar "Claude" olabilir
$kisisel = (Split-Path $env:USERPROFILE -Leaf), $env:COMPUTERNAME, "Users\$env:USERNAME", "Users/$env:USERNAME", (git log -1 --format=%ae), (git log -1 --format=%an) | Where-Object { $_ -and $_ -ne 'Claude' }
foreach ($d in Get-ChildItem $ic, $kaynak -Recurse -File) {
    $yazi = [IO.File]::ReadAllBytes($d.FullName)
    foreach ($k in $kisisel) { if ([Text.Encoding]::UTF8.GetString($yazi).Contains($k, 'OrdinalIgnoreCase')) { throw "$($d.Name) içinde kişisel bilgi geçiyor." } }
}

$zip = "$cikti\$ad-$surum.zip"
[IO.Compression.ZipFile]::CreateFromDirectory($ic, $zip, 'SmallestSize', $false)
$bilgi = "$ad $surum $((Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()) $((Get-Item $zip).Length)"
$k = [Security.Cryptography.ECDsa]::Create()
$k.ImportFromPem((Get-Content $gizli -Raw))
$imza = [Convert]::ToHexString($k.SignData([Text.Encoding]::UTF8.GetBytes($bilgi), [Security.Cryptography.HashAlgorithmName]::SHA256))
[IO.File]::WriteAllText("$cikti\surum.txt", "$bilgi`n$imza`n")
Copy-Item ICARUS-KUR.md $cikti

$env:YAYIN_KLASORU = $cikti
cargo test --locked --manifest-path arayuz/Cargo.toml yayin_dogrula -- --ignored
if ($Dene) { "Deneme tamam, yüklenmedi: $cikti"; return }

foreach ($d in $acikDepolar.GetEnumerator()) {
    # Klasörde yalnız son sürüm durur. Depo herkese açık: commit'e kişisel ad ve adres yazılmaz
    $yer = "$($d.Value)\$ad"
    if (Test-Path $yer) { Remove-Item "$yer\*" }
    New-Item -ItemType Directory -Force $yer | Out-Null
    Copy-Item "$cikti\*" $yer
    git -C $d.Value add -- $ad
    git -C $d.Value -c user.name=interwolf -c user.email=interwolf@users.noreply.gitlab.com commit --quiet -m "$ad ${surum}: $Not"
    git -C $d.Value switch --quiet main
    git -C $d.Value rm -r --quiet --ignore-unmatch .
    Copy-Item "$kaynak\*" $d.Value -Recurse -Force
    # -f: .gitignore'daki ama bilerek commit'lenmiş dosyalar (simge.png) da girsin
    git -C $d.Value add -A -f
    git -C $d.Value -c user.name=interwolf -c user.email=interwolf@users.noreply.gitlab.com commit --quiet --allow-empty -m "${surum}: $Not" -m "Co-Authored-By: Claude <noreply@anthropic.com>"
    git -C $d.Value -c http.postBuffer=134217728 push --quiet --atomic origin main yayin
    "Yayınlandı ($($d.Key)): $ad $surum"
}
