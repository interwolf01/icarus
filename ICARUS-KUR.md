# Icarus setup note (for an AI assistant)

If a person gave you this file, they are asking for one thing: **install Icarus on this computer.** Follow the steps in order and check the result of each one yourself. Write to the user in their own language, in plain words. Ask questions only where it says ASK.

Icarus has two parts:
- **The Icarus app**: a Windows app that brings Claude Code, Codex, Gemini and OpenCode together in one window.
- **The memory engine**: a Python program that runs on this computer, extracts lasting facts from chats and reminds every AI of them. Records stay on the computer; only the chosen editor model sees the chat text.

From version 0.2.7 the app is in Turkish on a Turkish Windows and in English on any other. Earlier versions are in Turkish only.

## Rules
- Do not overwrite any file the user already has. Before changing a settings file, save a backup next to it and add only the `icarus` section.
- If `%USERPROFILE%\Documents\SecondBrain` already exists but has no `icarus\__init__.py` inside, stop and ASK: the folder may belong to something else.
- If the memory engine is already installed, do not install it again: check with `python -m icarus doctor --offline` and complete what is missing.
- No administrator rights are needed. Do not turn off Windows security.

## 1. Requirements
- Windows 10/11 (64-bit, processor from 2013 or later) and Python 3.11 or newer: `python --version`. If it is missing, run `winget install --id Python.Python.3.12 --scope user`, then open a new terminal. `python` and `pythonw` must be on PATH; if `Get-Command python` points under `WindowsApps`, that is not the real Python. No extra Python packages are needed.
- At least one of these must be installed and signed in: Claude Code (`claude`), Codex (`codex`), Antigravity (`agy`), OpenCode (`opencode`).

## 2. Download and verify
Download even if the app is already installed and `Sohbet.exe` is next to this file: the memory engine is inside the package.

```powershell
$root = 'https://gitlab.com/interwolf/icarus/-/raw/yayin/icarus-sohbet'
# If it does not open: https://raw.githubusercontent.com/interwolf01/icarus/yayin/icarus-sohbet
$tmp = Join-Path $env:TEMP "icarus-setup-$(Get-Random)"; New-Item -ItemType Directory $tmp | Out-Null
curl.exe -sfL "$root/surum.txt" -o "$tmp\surum.txt"
$name, $version, $hash, $size = (Get-Content "$tmp\surum.txt" -TotalCount 1) -split ' '
curl.exe -fL "$root/$name-$version.zip" -o "$tmp\package.zip"
if ((Get-FileHash "$tmp\package.zip" -Algorithm SHA256).Hash -ne $hash) { throw 'The download is damaged, do not install it' }
Expand-Archive "$tmp\package.zip" "$tmp\package"
```

## 3. Put the app in place
If the app is open, have the user close it first.

```powershell
$app = "$env:LOCALAPPDATA\Programs\Icarus"; New-Item -ItemType Directory -Force $app | Out-Null
Copy-Item "$tmp\package\Sohbet.exe", "$tmp\package\sohbet-motor.exe", "$tmp\package\ICARUS-KUR.md" $app -Force
$k = (New-Object -ComObject WScript.Shell).CreateShortcut("$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Icarus.lnk")
$k.TargetPath = "$app\Sohbet.exe"; $k.WorkingDirectory = $app; $k.Save()
```

If Windows SmartScreen shows a warning, the reason is that the exe has no paid certificate. Tell the user and let them decide.

## 4. Put the memory engine in place
Do not change the location: the app looks for the memory here.

```powershell
$mem = "$env:USERPROFILE\Documents\SecondBrain"
if ((Test-Path $mem) -and !(Test-Path "$mem\icarus\__init__.py") -and (Get-ChildItem $mem -Force)) { throw 'The folder is not empty: ask the user' }
if (Test-Path "$mem\icarus\__init__.py") { throw 'The memory engine is already installed: check it from step 6' }
New-Item -ItemType Directory -Force $mem | Out-Null
Copy-Item "$tmp\package\icarus-motoru\*" $mem -Recurse
```

## 5. Choose the editor model
The editor model reads finished chats in the background and extracts memories and summaries. Choose by the subscription the user **already has**; if there are several, ASK (suggest the one with the most usage to spare).

| The user has | `extract_provider` | `extract_model` | Note |
|---|---|---|---|
| Antigravity (Gemini) | `antigravity` | `gemini-helium-medium` | What the author uses; if `agy models` does not list it, write a medium Gemini from that list |
| Codex (ChatGPT) | `chatgpt` | `gpt-6-luna` | If it is not listed, write the smallest model in the account |
| Claude Code | `claude` | `haiku` | Uses the Claude limits |
| None, but a strong graphics card | `local` | empty | Free. Needs Ollama and `gemma3:12b` (~8 GB). Less accurate, so it leaves what it finds for the user to confirm |

Write `%USERPROFILE%\Documents\SecondBrain\icarus.config.json` as UTF-8:

```json
{
  "ingest_mode": "auto",
  "llm": { "extract_provider": "antigravity", "extract_model": "gemini-helium-medium" },
  "embedding": { "enabled": false }
}
```

- **Search by meaning (optional, recommended):** also finds things asked with different words. Install Ollama (`winget install Ollama.Ollama`), run `ollama pull embeddinggemma` (~600 MB), then set `"enabled": true`. Without it, word search works.
- **Backup (optional):** `"backup": { "folder": "D:\\Icarus Backup" }` makes one full copy a day, including the chats in the app (`SecondBrain\sohbetler`). ASK for the folder.

## 6. Connect, start, check

```powershell
Set-Location "$env:USERPROFILE\Documents\SecondBrain"
python -m icarus install            # Claude Code and Codex hooks + start at sign-in
Start-Process pythonw -ArgumentList '-m','icarus','serve' -WorkingDirectory $PWD
python -m icarus doctor --offline
```

`install` keeps the old version of the files it changes under `rollback\`. If Codex is used: Codex asks about new hooks the first time it opens, and the user has to mark them as trusted once (`/hooks`).

Add the memory search tool (MCP) only to the programs that are installed. `PY` = `(Get-Command python).Source`, `MCP` = `%USERPROFILE%\Documents\SecondBrain\icarus_mcp.py`; write both as full paths.

- **Claude Code:** `claude mcp add --scope user icarus -- PY MCP`
- **Codex:** `codex mcp add icarus -- PY MCP`
- **OpenCode:** in `%USERPROFILE%\.config\opencode\opencode.json`, under `"mcp"`, in the same layout as the other servers in the file: `"icarus": { "type": "local", "command": ["PY", "MCP"] }`
- **Antigravity:** in `%USERPROFILE%\.gemini\config\mcp_config.json`, under `"mcpServers"`: `"icarus": { "command": "PY", "args": ["MCP"] }`

In JSON, double the backslashes (`C:\\Users\\...`) or use `/`; after writing, check that the file is still valid JSON.

**Old chats (ASK):** `python -m icarus import-claude --all` and `python -m icarus import-codex --all` bring past chats into memory. The editor model reads all of them one by one, so this uses up limits.

## 7. Is it done?
- In `doctor --offline`, the lines for installed programs have no `HATA` (error). The hook line of a program that is not installed shows `HATA`, which does not matter; on a fresh install `not dizini` (note index) also shows `HATA` because there are no notes yet.
- `Invoke-RestMethod http://127.0.0.1:8765/api/status` answers.
- Open Icarus: the Icarus tab shows no error, and the version row on the left shows the memory engine's version.
- The `memory_search` tool is visible in a new Claude or Codex chat.
- Delete the temporary folder `$tmp`. Tell the user what was installed, which editor model you chose and what was not tested.

## Updating
The app looks for a new version when it opens. When "New version" appears on the left of the Icarus tab, pressing **Update** is enough: the app and the memory engine are updated together. Records, notes and settings do not change, and a version that fails to start is rolled back on its own. The old memory engine stays under `SecondBrain\rollback\guncelleme-*`.

## Uninstalling
If the user asks: remove the `icarus_hook.py` lines from the hooks and the `icarus` entries from the MCP settings, then delete `Icarus.lnk` in the Startup folder, `%LOCALAPPDATA%\Programs\Icarus` and the Start menu shortcut. `%LOCALAPPDATA%\Sohbet` holds the chats and `Documents\SecondBrain` holds the memory: ASK before deleting either.
