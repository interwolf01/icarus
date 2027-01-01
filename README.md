# Icarus

Claude Code, Codex, Gemini (Antigravity) ve OpenCode'u tek pencerede toplayan Windows uygulaması. Rust ile yazıldı; WebView ya da Electron kullanmaz.

Her program kendi girişinle çalışır: Icarus bilgisayarında kurulu olan programı açar, abonelik ya da anahtar vermez.

## Kurulum

[ICARUS-KUR.md](ICARUS-KUR.md) dosyasını yapay zekâna ver, kurulumu o yapar. Hazır paket [`yayin`](../../tree/yayin/icarus-sohbet) dalındadır. Windows 10/11 ve 2013 sonrası bir işlemci gerekir.

## Kaynaktan derleme

```
cargo build --release --locked --manifest-path motor/Cargo.toml
cargo build --release --locked --manifest-path arayuz/Cargo.toml
```

`target\release\sohbet-motor.exe` ile `arayuz\target\release\sohbet-arayuz.exe` aynı klasöre konur.

- `motor/`: arka plan programı
- `arayuz/`: pencere (Rust + Slint)
- [PROTOKOL.md](PROTOKOL.md): ikisinin konuşma biçimi

## Destek

Olduğu gibi paylaşılıyor, destek sözü verilmez. Kod buraya sürüm çıktıkça gelir.

## Lisans

[MIT](LICENSE). `arayuz/vendor/i-slint-backend-winit` Slint'e aittir, değiştirilmiş kopyadır ve kendi lisansıyla (`LICENSES/`) gelir.

[![Made with Slint](https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png)](https://slint.dev)

Icarus; Anthropic, OpenAI, Google ya da OpenCode'un ürünü değildir ve onlarla bağlantısı yoktur.
