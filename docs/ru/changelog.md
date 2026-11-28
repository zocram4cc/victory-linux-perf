[English](../en/changelog.md) · **Русский**

# Технический список изменений (Wave 13 и история)

[Назад к README](../../README.ru.md)

## Wave 13 (Текущий релиз на `main`)

### Лаунчер, UX и брендинг
- **Новый `.NET 8 WPF` GUI-лаунчер v1 (`RAZDA4A XEN Launcher.exe`):** ноль внешних NuGet-зависимостей, тёмная графитовая тема с кастомным тёмным ComboBox, мастер первого запуска, диагностика GPU/VRAM/RAM/pagefile/Smart App Control, живой бейдж Wave + сверка SHA-256 с `SHA256SUMS.txt`, кастомайзер с описаниями, прогрев шейдеров, бэкап/восстановление сейвов, UAC-помощник pagefile и оффлайн-экспорт санитизированного ZIP-репорта с предпросмотром.
- **Опциональный пропуск стартовых заставок (`VICTORY_SKIP_INTRO=1`):** перематывает стартовые Bink-ролики в памяти (хук `BinkWait`/`BinkNextFrame`) и автоматически отключается с началом 3D-рендера (`>= 200` draw-вызовов за кадр).
- **Живая плашка компиляции шейдеров:** сама показывает `COMPILING SHADERS: N LEFT — PLEASE WAIT` в верхней части экрана при фоновой компиляции пайплайнов (даже при выключенном F3-оверлее) и исчезает при `0`.
- **Честный двойной HUD `NATIVE / FG` и брендинг RAZDA4A XEN:** раздельный вывод нативного FPS и Frame Generation в оверлее и заголовке окна.
- **`.bat`-скрипты без UTF-8 BOM:** удалён BOM во всех скриптах запуска и пресетах (включая `config.bat`).

### Рантайм GPU, CPU и стабильность
- **Канонизация SRV/UAV (`canonical_placed`):** худшие спайки `heap_buffers` снижены в **4.5×** (`136.8 мс` → `30.4 мс`).
- **`DirectSrvCache` + `SrvReadableCache` + `HostList::write_epoch()`:** ускоренный поиск дескрипторов и трекинг эпох записи.
- **Слитый AVX2 `Shadow::take` + батчинг `card_changed_runs`:** более быстрое сканирование изменённых страниц copy-back.
- **Lock-free fast-path в `watch.rs`:** быстрый путь `PROTECTED.any` в `title_memory_written` и общий fast-path в `title_memory_allocated`.
- **Фиксы текстур и очередей:** консольные форматы текстур `189`, `190`, `191`; сохранение `ResourceMinLODClamp` в `tiles.rs`; трекинг `tables_done` на `submit_split`.
- **Интеграции сообщества и апстрима:** PR #1 (8 ГБ Safe Mode под живой бюджет), PR #2 (фикс водных тайлов wave32), PR #3 (low-4 GiB и краш-логи) + 6 апстрим-фиксов корректности шейдеров.
- **Новый пресет `Wave 13 FPS` (`presets\5_Wave13_FPS_Experimental.bat`):** `VICTORY_THIN_THREADS=6`, `VICTORY_WC_KEEP_STORES=1`, `VICTORY_HEAP_RECHECK=0`, `VICTORY_PIPELINE_WAIT_MS=16`, `VICTORY_LANE_CORE=1`.

## Wave 11 и ранние вехи

- **Починены деревья, листва и пропы:** устранены `372–575` принудительных `NULL` невыровненных raw buffer views/кадр в `LIST_VIEWS` + поддержка `SW_64KB_D`.
- **Переносимый бинарь `x86-64-v3`:** полный AVX2/BMI2/FMA на AMD Zen 2–5 и Intel Haswell–Arrow Lake.
- **Отрисовка и апскейл:** 3-слотовый RGBA8-захват `HUDLessColor` для FSR 3.1.6 FG, tearing swapchain, нативный AMD FSR 4.1.2 ML (откат на FSR 3.1), ожидание compute `5000 мс` (лица персонажей), защита от краш-шейдера RDNA4 (`240cb516c1af0bc3`), встроенный Agility SDK 620 `D3D12Core.dll` для Windows 10.
- **Защита от OOM на 16 ГБ RAM:** ограниченные пулы прелюдий, `recycle_landed`, упреждающий `emergency_reclaim`, динамический DXGI Auto-VRAM (8/12/16/24 ГБ) и опциональные NVMe-страницы (`VICTORY_FILE_PHYSICAL`).

## Смотрите также

- [Как запускать, пресеты и Linux](running.md)
- [Замеры производительности](performance.md)
- [FAQ, совместимость железа и решение проблем](faq-and-troubleshooting.md)
- [Безопасность, контрольные суммы и сборка из исходников](security-and-build.md)
