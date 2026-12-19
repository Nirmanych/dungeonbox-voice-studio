<div align="center">

# DungeonBox Voice Studio

**Custom neural and offline voices for DungeonBox.**

A native utility written in **Rust (Win32 + Direct2D + DirectWrite + DWM)** that
connects **Fish Audio** neural voices and local offline **Silero SAPI5** voices
to **DungeonBox**, with automatic Narrator/NPC voice routing and a 15s timeout
patch.

[![Stars](https://img.shields.io/github/stars/Nirmanych/dungeonbox-voice-studio?style=for-the-badge&color=7c73ff&labelColor=1f1d31)](https://github.com/Nirmanych/dungeonbox-voice-studio)
[![Platform](https://img.shields.io/badge/Windows-10%20%2F%2011-0dbd8b?style=for-the-badge&labelColor=1f1d31)](https://github.com/Nirmanych/dungeonbox-voice-studio/releases/latest)
[![License](https://img.shields.io/github/license/Nirmanych/dungeonbox-voice-studio?style=for-the-badge&color=4c5265&labelColor=1f1d31)](LICENSE)
[![Latest](https://img.shields.io/github/v/release/Nirmanych/dungeonbox-voice-studio?style=for-the-badge&color=c8d6e5&labelColor=1f1d31&label=latest)](https://github.com/Nirmanych/dungeonbox-voice-studio/releases/latest)

[**Download latest**](https://github.com/Nirmanych/dungeonbox-voice-studio/releases/latest) ·
[Quick start](#quick-start) ·
[Good to know](#good-to-know) ·
[Security & VirusTotal](#security--virustotal) ·
[Русская версия](README.ru.md)

</div>

This document is also available in:

- [**Russian / Русский**](README.ru.md)

---

![DungeonBox Voice Studio overview](dungeonbox_voicestudio.jpeg)

<sub>Overview tab: one-click setup, 15s Foxtail.dll timeout patch, and live TTS latency monitor.</sub>

## What DungeonBox Voice Studio does

DungeonBox Voice Studio replaces DungeonBox's default TTS wrapper with a fast,
native Rust implementation and gives you a clean desktop UI to manage voices,
roles, API keys, and patches without editing game files by hand.

### Voices and roles

- **Separate Narrator and NPC voices.** Assign one voice to the Narrator and
  player answers, and a different voice to all NPCs. Speaker roles are detected
  automatically from `session-live.log`.
- **Neural cloud or local offline.** Use **Fish Audio** free-tier models
  (`s3-pro-free` or the faster `s2.1-pro-free`) for expressive character voices,
  and keep local **Silero SAPI5** voices ready for instant offline fallback.
- **Silent in-app preview.** Test any configured voice directly inside the
  studio without launching the game or flashing console windows.

### Built for DungeonBox

- **Version-independent 15s timeout patch.** Extends `Foxtail.dll`'s hardcoded
  5s TTS timeout to 15s for both `RTSpeakerService` and player answer
  narration, preventing long lines from being cut off.
- **Disable built-in cloud voice.** Sets `USE_AI_TTS = 0` so the game stops
  overriding your chosen voice with its default cloud speaker.
- **Local WAV cache (up to 200 MB).** Repeated lines replay instantly
  (`0–2 ms`) without spending extra API requests.
- **Full rollback in one click.** **Restore All** puts back original
  `Foxtail.dll` and `RTVoiceTTSWrapper.exe` backups and restores game settings.

### Shareable with friends

- **One standalone file (`~848 KB`).** `DungeonBoxVoiceStudio.exe` embeds
  `RTVoiceTTSWrapper.exe` and links the C runtime statically (`+crt-static`) —
  no `.NET` or Visual C++ Redistributable required.
- **Safe voice pack export/import.** Share `.ini` voice packs with your party;
  your personal Fish Audio API key is never included in exported files.

## Quick start

1. **Download** `DungeonBoxVoiceStudio.exe` from
   **[Releases](https://github.com/Nirmanych/dungeonbox-voice-studio/releases/latest)**
   and place it in any folder.
2. *(Recommended)* Install free offline **Silero SAPI5** voices from
   [snakers4/silero-models](https://github.com/snakers4/silero-models)
   (`SileroTTS_Ru_Setup`) as administrator.
3. Get a free API key at [fish.audio](https://fish.audio) (**API Keys**) and
   paste it into the **Fish Audio** tab (`s3-pro-free` or `s2.1-pro-free`).
4. **Close DungeonBox**, open the **Overview** tab, and click
   **Install All (1-Click)**. Then pick your voices on **Voices & Roles** and
   click **Apply to Game**.

## Good to know

- **Windows 10 / 11 (x64).** Native Win32 + Direct2D binary; no external
  runtime dependencies are required.
- **Survives Steam game updates.** The `Foxtail.dll` patcher uses
  version-independent CIL signatures that wildcard .NET metadata token RIDs, and
  checks `.bak` file sizes before restoring so an older backup never overwrites
  a newer game update.
- **Close DungeonBox before patching.** `Foxtail.dll` is locked while the game
  is running. Voice selection, Fish Audio packs, and previews work anytime.
- **Free Fish Audio tiers.** `s3-pro-free` and `s2.1-pro-free` work out of the
  box under Fish Audio's free tier. If the API is slow or times out, Silero
  SAPI5 takes over automatically as the fallback voice.
- **Fully reversible.** **Restore All** restores `Foxtail.dll` and
  `RTVoiceTTSWrapper.exe` from `.bak` and resets `USE_AI_TTS`.

## Security & VirusTotal

> The binary is not signed with a paid EV code-signing certificate, so Windows
> SmartScreen or individual antivirus heuristics may show a warning on first
> launch. The source code is completely open — you can inspect it or build the
> `.exe` yourself with a single command below.

| File | Size | SHA-256 | VirusTotal |
| :--- | :--- | :--- | :--- |
| `DungeonBoxVoiceStudio.exe` | `848.00 KB` | `F7AB7C279151CE2BD21DBC85189F03B05CDEEE68538317DB53192D82C90FC3C1` | [Check on VirusTotal](https://www.virustotal.com/gui/file/F7AB7C279151CE2BD21DBC85189F03B05CDEEE68538317DB53192D82C90FC3C1) |
| `RTVoiceTTSWrapper.exe` *(embedded)* | `329.50 KB` | `92761D506F3413E6D4A58D1C7DE17CC807C7D6A9182B5F32CA0947771A16AF74` | [Check on VirusTotal](https://www.virustotal.com/gui/file/92761D506F3413E6D4A58D1C7DE17CC807C7D6A9182B5F32CA0947771A16AF74) |

## Build from source

Requires the **Rust MSVC toolchain** and **Build Tools for Visual Studio /
Windows SDK**.

```powershell
.\build.ps1
```

Built binaries are written to `target\release\DungeonBoxVoiceStudio.exe` and
`target\release\RTVoiceTTSWrapper.exe`.

## AI Transparency

I use latest Google models for research, drafting, review and debugging. I
review and test changes, decide what ships, and own the engineering and
trust-boundary decisions.

## License

DungeonBox Voice Studio is free and open-source software licensed under the
[MIT License](LICENSE).

<div align="center">

---

<sub>[Releases](https://github.com/Nirmanych/dungeonbox-voice-studio/releases) · [Issues](https://github.com/Nirmanych/dungeonbox-voice-studio/issues) · [Русский](README.ru.md) · [License](LICENSE)</sub>

</div>
