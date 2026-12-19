<div align="center">

# DungeonBox Voice Studio

**Кастомная нейросетевая и офлайн-озвучка для DungeonBox.**

Нативная утилита на **Rust (Win32 + Direct2D + DirectWrite + DWM)**, которая
подключает нейросетевые голоса **Fish Audio** и локальные офлайн-голоса
**Silero SAPI5** к **DungeonBox**, автоматически разделяет роли Рассказчика и
НПС и снимает ограничение таймаута в 5 секунд.

[![Stars](https://img.shields.io/github/stars/Nirmanych/dungeonbox-voice-studio?style=for-the-badge&color=7c73ff&labelColor=1f1d31)](https://github.com/Nirmanych/dungeonbox-voice-studio)
[![Platform](https://img.shields.io/badge/Windows-10%20%2F%2011-0dbd8b?style=for-the-badge&labelColor=1f1d31)](https://github.com/Nirmanych/dungeonbox-voice-studio/releases/latest)
[![License](https://img.shields.io/github/license/Nirmanych/dungeonbox-voice-studio?style=for-the-badge&color=4c5265&labelColor=1f1d31)](LICENSE)
[![Latest](https://img.shields.io/github/v/release/Nirmanych/dungeonbox-voice-studio?style=for-the-badge&color=c8d6e5&labelColor=1f1d31&label=latest)](https://github.com/Nirmanych/dungeonbox-voice-studio/releases/latest)

[**Скачать релиз**](https://github.com/Nirmanych/dungeonbox-voice-studio/releases/latest) ·
[Быстрый старт](#быстрый-старт) ·
[Полезно знать](#полезно-знать) ·
[Безопасность и VirusTotal](#безопасность-и-virustotal) ·
[English version](README.md)

</div>

Этот документ также доступен на:

- [**English / Английский**](README.md)

---

![Обзор DungeonBox Voice Studio](dungeonbox_voicestudio.jpeg)

<sub>Вкладка «Обзор»: установка в 1 клик, патч таймаута Foxtail.dll до 15 секунд и живой график задержек TTS.</sub>

## Что умеет DungeonBox Voice Studio

DungeonBox Voice Studio заменяет стандартную обёртку озвучки в DungeonBox на
быструю нативную реализацию на Rust и даёт удобный интерфейс для настройки
голосов, ролей, API-ключа и патчей без ручного редактирования файлов игры.

### Голоса и роли

- **Отдельные голоса для Рассказчика и НПС.** Назначьте один голос для
  рассказчика и ответов игрока, а другой — для всех НПС. Роли определяются
  автоматически по `session-live.log`.
- **Облачные нейросети и локальный офлайн.** Используйте бесплатные модели
  **Fish Audio** (`s3-pro-free` или более быструю `s2.1-pro-free`) для
  выразительных голосов персонажей и держите **Silero SAPI5** как мгновенный
  офлайн-резерв.
- **Тихий предпросмотр прямо в программе.** Проверяйте любой голос без запуска
  игры и без мигающих консольных окон.

### Сделано специально для DungeonBox

- **Версионно-независимый патч таймаута 15с.** Увеличивает жёсткий 5-секундный
  таймаут озвучки в `Foxtail.dll` до 15 секунд (`RTSpeakerService` и озвучка
  ответа игрока), чтобы длинные фразы не обрывались.
- **Отключение встроенного облачного голоса.** Устанавливает
  `USE_AI_TTS = 0`, чтобы игра не подменяла выбранный вами голос на
  стандартного облачного диктора.
- **Локальный WAV-кэш (до 200 МБ).** Повторяющиеся фразы воспроизводятся
  мгновенно (`0–2 мс`) без повторных обращений к API.
- **Полный откат в один клик.** Кнопка **«Откатить всё»** возвращает
  оригинальные `Foxtail.dll` и `RTVoiceTTSWrapper.exe` из `.bak` и сбрасывает
  настройки игры.

### Удобно делиться с друзьями

- **Один автономный файл (`~848 КБ`).** `DungeonBoxVoiceStudio.exe` уже
  содержит встроенную обёртку `RTVoiceTTSWrapper.exe` и слинкован со статическим
  CRT (`+crt-static`) — `.NET` и `Visual C++ Redistributable` не нужны.
- **Безопасный обмен паками голосов.** Экспорт и импорт `.ini`-паков для
  вашей компании без сохранения вашего личного API-ключа Fish Audio.

## Быстрый старт

1. **Скачайте** `DungeonBoxVoiceStudio.exe` из раздела
   **[Releases](https://github.com/Nirmanych/dungeonbox-voice-studio/releases/latest)**
   и поместите в любую папку.
2. *(Рекомендуется)* Установите бесплатные офлайн-голоса **Silero SAPI5** со
   страницы [snakers4/silero-models](https://github.com/snakers4/silero-models)
   (`SileroTTS_Ru_Setup`) от имени администратора.
3. Получите бесплатный API-ключ на [fish.audio](https://fish.audio)
   (**API Keys**) и вставьте его на вкладке **«Fish Audio»** (модели
   `s3-pro-free` или `s2.1-pro-free`).
4. *(Опционально)* Скачайте готовый [пак русскоязычных голосов Fish Audio (RU)](https://github.com/Nirmanych/dungeonbox-voice-studio/releases/tag/voices-ru-v1) из раздела **Releases** и импортируйте его на вкладке **«Fish Audio»** кнопкой **«Импорт…»**.
5. **Закройте DungeonBox**, откройте вкладку **«Обзор»** и нажмите
   **«Установить всё в 1 клик»**, затем выберите голоса на вкладке
   **«Голоса и роли»** и нажмите **«Применить к игре»**.

## Полезно знать

- **Windows 10 / 11 (x64).** Нативный бинарник Win32 + Direct2D без внешних
  зависимостей.
- **Устойчивость к обновлениям Steam.** Патчер `Foxtail.dll` использует
  версионно-независимые CIL-сигнатуры (с маскированием RID .NET metadata-токенов)
  и проверяет размер `.bak` перед откатом, чтобы старый бэкап никогда не
  перезаписал новую версию игры.
- **Закрывайте DungeonBox перед патчем.** Во время работы игры `Foxtail.dll`
  заблокирован. Настройка голосов, паков Fish Audio и предпросмотр доступны в
  любое время.
- **Бесплатные модели Fish Audio.** `s3-pro-free` и `s2.1-pro-free` работают
  бесплатно в рамках лимитов сервиса. Если API отвечает долго или с ошибкой,
  автоматически подхватывается резервный голос Silero SAPI5.
- **Полная обратимость.** **«Откатить всё»** восстанавливает `Foxtail.dll` и
  `RTVoiceTTSWrapper.exe` из `.bak` и возвращает `USE_AI_TTS` к исходному
  значению.

## Безопасность и VirusTotal

> Бинарный файл не подписан платным EV-сертификатом, поэтому Windows
> SmartScreen или эвристика отдельных антивирусов могут показывать
> предупреждение при первом запуске неизвестного `.exe`. Исходный код
> полностью открыт — вы можете проверить его или собрать `.exe` самостоятельно
> одной командой ниже.

| Файл | Размер | SHA-256 | VirusTotal |
| :--- | :--- | :--- | :--- |
| `DungeonBoxVoiceStudio.exe` | `848.00 KB` | `F7AB7C279151CE2BD21DBC85189F03B05CDEEE68538317DB53192D82C90FC3C1` | [Проверить на VirusTotal](https://www.virustotal.com/gui/file/F7AB7C279151CE2BD21DBC85189F03B05CDEEE68538317DB53192D82C90FC3C1) |
| `RTVoiceTTSWrapper.exe` *(вшита внутрь)* | `329.50 KB` | `92761D506F3413E6D4A58D1C7DE17CC807C7D6A9182B5F32CA0947771A16AF74` | [Проверить на VirusTotal](https://www.virustotal.com/gui/file/92761D506F3413E6D4A58D1C7DE17CC807C7D6A9182B5F32CA0947771A16AF74) |

## Сборка из исходников

Требуется **Rust (MSVC toolchain)** и установленные **Build Tools for Visual
Studio / Windows SDK**.

```powershell
.\build.ps1
```

Готовые файлы появятся в `target\release\DungeonBoxVoiceStudio.exe` и
`target\release\RTVoiceTTSWrapper.exe`.

## AI Transparency

Использую новейшие модели Google для исследования, подготовки черновиков, ревью и отладки. Изменения проверяю и тестирую сам, сам решаю, что попадает в релиз, и несу ответственность за инженерные решения и границы доверия.

## Лицензия

DungeonBox Voice Studio — свободное ПО с открытым исходным кодом под лицензией
[MIT](LICENSE).

<div align="center">

---

<sub>[Releases](https://github.com/Nirmanych/dungeonbox-voice-studio/releases) · [Issues](https://github.com/Nirmanych/dungeonbox-voice-studio/issues) · [English](README.md) · [Лицензия](LICENSE)</sub>

</div>
