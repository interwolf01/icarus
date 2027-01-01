<p align="center">
  <img src="gorsel/simge.png" width="112" alt="Icarus icon">
</p>

<h1 align="center">Icarus</h1>

<p align="center">Claude Code, Codex, Gemini and OpenCode in one Windows window, with a shared memory.</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-a8452a?style=flat-square" alt="MIT license"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-a8452a?style=flat-square" alt="Windows 10 and 11">
  <img src="https://img.shields.io/badge/Rust-Slint-a8452a?style=flat-square" alt="Written in Rust with Slint">
</p>

<p align="center">
  <img src="gorsel/gosterim.gif" width="900" alt="Opening a chat, the model menu, the usage panel, a manager chat and the memory page">
</p>

Icarus runs the coding tools already installed on your PC and puts their chats in one place. You sign in to each tool yourself. Icarus does not provide a subscription or an API key.

It is written in Rust and does not use WebView or Electron. A tool starts when you send a message and closes when its answer is done, so idle chats keep no AI process in memory.

**[Get the latest package](https://github.com/interwolf01/icarus/tree/yayin/icarus-sohbet)** · [Setup](#install)

> The interface and the setup note are in Turkish. There is no English version yet.

## What it does

<table>
  <tr>
    <td width="50%"><img src="gorsel/modeller.png" alt="Model menu with favorites and models from each tool"><br><b>One model menu.</b> Switch between tools in the same chat; recent messages are passed along. Pin favorites and pick them with <code>Ctrl+1</code> to <code>Ctrl+9</code>.</td>
    <td width="50%"><img src="gorsel/sohbet.png" alt="An answer with its steps, changed files and an undo button"><br><b>Changes you can undo.</b> Each answer lists the files it changed. Undo brings them back without touching your own Git history.</td>
  </tr>
  <tr>
    <td><img src="gorsel/limitler.png" alt="Usage bars for two Claude accounts, Codex and Gemini"><br><b>Usage limits.</b> See how much is used and when it resets, separately for each Claude account.</td>
    <td><img src="gorsel/yonetici.png" alt="A manager chat following three other chats"><br><b>Manager chats.</b> Let one chat follow others until their tasks are done. Merging a branch is always left to you.</td>
  </tr>
  <tr>
    <td><img src="gorsel/hafiza.png" alt="Saved preferences, projects and decisions"><br><b>Shared memory.</b> Preferences and decisions from past chats are available to every connected tool. You can edit, archive or restore each one.</td>
    <td><img src="gorsel/notlar.png" alt="A short note and the list of notes"><br><b>Notes.</b> Plain notes next to your chats. They are not sent to any AI.</td>
  </tr>
</table>

You can also choose how much each chat may do: read only, ask first, or work on its own.

## Install

You need Windows 10 or 11 (64-bit), a processor from 2013 or later, Python 3.11 or later for the memory engine, and at least one of these tools, signed in: Claude Code, Codex, Antigravity (Gemini) or OpenCode.

1. Give [`ICARUS-KUR.md`](ICARUS-KUR.md) to one of those tools and ask it to install Icarus. The note downloads the package, checks its SHA-256 and sets up the app and the memory engine.
2. Windows SmartScreen may warn you because the files have no paid code-signing certificate. Choose **More info**, then **Run anyway** if you trust the source.

**Updates.** Icarus checks for a new version when it opens. Nothing is installed until you press **Güncelle** (Update). The package is checked against a signature, and the old version comes back if the new one fails to start.

## Shortcuts

| Keys | Action |
|---|---|
| `Enter` | Send |
| `Shift+Enter` | New line |
| `Ctrl+1` … `Ctrl+9` | Pick a favorite model |
| `Esc` | Close the menu, or stop the running answer |

## Privacy

Icarus has no account of its own and no telemetry. Chats, notes and memory are stored on your PC. Data leaves it only in these ways:

- **Your messages** go to the AI tool you picked, under that tool's own terms. Saved memory can be added to them.
- **Memory:** a model you choose during setup reads finished chats to extract facts and summaries. If you choose a cloud model, the chat text goes to that provider. A local model through Ollama is also possible.
- **Updates:** the version file and packages come from this project's GitLab and GitHub pages.
- **Weekly improvement report:** the memory engine searches Hacker News with fixed topics. Nothing personal is in the search.

## Good to know

- Gemini cannot run in read only or ask first mode. OpenCode cannot ask for permission, so it has only read only and full access.
- Undo is off for very large folders: more than 30,000 files or 1 GB.
- The microphone button is only a drawing for now.
- Shared as is, without a promise of support. Code arrives here with each release.

## Build from source

You need Rust 1.95 or later with the `x86_64-pc-windows-gnu` toolchain, and `windres` from MinGW-w64 on your `PATH`.

```sh
git clone https://github.com/interwolf01/icarus.git
cd icarus
cargo build --release --locked --manifest-path motor/Cargo.toml
cd arayuz
cargo build --release --locked
```

Put `target\release\sohbet-motor.exe` and `arayuz\target\release\sohbet-arayuz.exe` in the same folder and run the second one. This builds the app only; the memory engine comes with the package.

- `motor/`: the background program that runs the tools
- `arayuz/`: the window
- [`PROTOKOL.md`](PROTOKOL.md): how the two talk to each other

The code and its comments are in Turkish.

## License

[MIT](LICENSE). `arayuz/vendor/i-slint-backend-winit` is a modified copy from Slint and keeps its own license (`LICENSES/`).

<a href="https://slint.dev"><img src="https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png" width="140" alt="Made with Slint"></a>

Icarus is not made by or affiliated with Anthropic, OpenAI, Google or OpenCode.
