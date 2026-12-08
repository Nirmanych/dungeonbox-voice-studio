# DungeonBox Voice Studio

![Logo](dungeonbox_voicestudio.jpeg)

Нативная утилита на **Rust (Win32 + Direct2D + DirectWrite + DWM)** для подключения качественной русской и мультиязычной озвучки в **DungeonBox**: поддерживаются нейросетевые голоса сервиса **Fish Audio** и локальные офлайн-голоса **Silero TTS**.

- **Один автономный файл (`~848 КБ`):** `DungeonBoxVoiceStudio.exe` уже содержит встроенную обёртку `RTVoiceTTSWrapper.exe` и не требует установки `.NET` или `Visual C++ Redistributable`.
- **Отдельные голоса:** можно задать разные голоса для **Рассказчика** и **всех НПС** (определяется автоматически по `session-live.log`) + мгновенный резервный голос **Silero**.
- **Патч таймаута `Foxtail.dll` (5с → 15с):** исправляет обрыв длинных фраз и первого варианта ответа игрока (`RTSpeakerService` и `TextSpeaker`).
- **Локальный WAV-кэш (до 200 МБ):** повторяющиеся фразы в игре проигрываются мгновенно (`0–2 мс`) без повторных запросов к API.
- **Обмен паками голосов:** экспорт/импорт `.ini` без вашего API-ключа.
- **Полная обратимость:** кнопка **«Откатить всё»** восстанавливает оригинальные файлы из `.bak` и возвращает настройки игры.

---

## Быстрый старт (для пользователей)

1. **Скачайте** `DungeonBoxVoiceStudio.exe` из раздела **[Releases](../../releases/latest)** и поместите в любую папку.
2. *(Рекомендуется)* Установите бесплатные офлайн-голоса **Silero SAPI5** со страницы [snakers4/silero-models](https://github.com/snakers4/silero-models) (`SileroTTS_Ru_Setup`) от имени администратора.
3. Получите бесплатный API-ключ на [fish.audio](https://fish.audio) (**API Keys**) и вставьте его на вкладке **«Fish Audio»** (рекомендуемые бесплатные модели: `s3-pro-free` или более быстрая `s2.1-pro-free`).
4. **Закройте DungeonBox**, откройте вкладку **«Обзор»** и нажмите **«Установить всё в 1 клик»**, затем выберите голоса на вкладке **«Голоса и роли»** и нажмите **«Применить к игре»**.

---

## Безопасность и VirusTotal

> Бинарный файл не подписан платным EV-сертификатом, поэтому Windows SmartScreen или эвристика отдельных антивирусов могут показывать предупреждение при первом запуске неизвестного `.exe`.
> Исходный код полностью открыт — вы можете проверить его или собрать `.exe` самостоятельно одной командой (см. ниже).

| Файл | Размер | SHA-256 | VirusTotal |
| :--- | :--- | :--- | :--- |
| `DungeonBoxVoiceStudio.exe` | `848.00 KB` | `56C7F7DE6B5AB0EB137FE99BD5F73E1BB6B1A33FC4AAB49B02551DC817CB849A` | [Проверить на VirusTotal](https://www.virustotal.com/gui/file/56C7F7DE6B5AB0EB137FE99BD5F73E1BB6B1A33FC4AAB49B02551DC817CB849A) |
| `RTVoiceTTSWrapper.exe` *(вшита внутрь)* | `329.50 KB` | `E366285EC04088C8E06CC13CA932F0D0800AB79BBDBC6F969C25126C94FA8746` | [Проверить на VirusTotal](https://www.virustotal.com/gui/file/E366285EC04088C8E06CC13CA932F0D0800AB79BBDBC6F969C25126C94FA8746) |

---

## Сборка из исходников

Требуется **Rust (MSVC toolchain)** и установленные **Build Tools for Visual Studio / Windows SDK**.

```powershell
.\build.ps1
```

Готовые файлы появятся в `target\release\DungeonBoxVoiceStudio.exe` и `target\release\RTVoiceTTSWrapper.exe`.

## Лицензия

[MIT](LICENSE)
