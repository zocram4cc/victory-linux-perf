<p align="center">
  <span style="font-size:64px">🦋</span>
</p>

<h1 align="center">RAZDA4A XEN</h1>

<p align="center">
  Open-source Direct3D 12 рантайм и GUI-лаунчер для AMD RDNA2+.<br>
  <b>Wave 13</b> · <b>15–18 native / 30–36 FG</b> (Ryzen 5 5600) · <b>~31 native / 62–63 FG</b> (Ryzen 7 7800X3D)
</p>

<p align="center">
  <img alt="Релиз: Wave 13" src="https://img.shields.io/badge/release-Wave%2013-2ea44f">
  <a href="https://github.com/crossducking/RAZDA4A-XEN/archive/refs/heads/main.zip"><img alt="Скачать main ZIP" src="https://img.shields.io/badge/download-main%20ZIP-0969da"></a>
  <a href="https://github.com/crossducking/RAZDA4A-XEN/tree/dev"><img alt="Исходники в dev" src="https://img.shields.io/badge/source-dev%20branch-6f42c1"></a>
  <a href="LICENSE"><img alt="Лицензия GPL-3.0-or-later" src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue"></a>
</p>

<p align="center">
  <a href="README.md">English</a> · <b>Русский</b>
</p>

## О проекте и какую ветку брать (`main` vs `dev`)

**RAZDA4A XEN** — open-source слой совместимости Direct3D 12 и удобный лаунчер, заточенный под **6-ядерные CPU, 16 ГБ ОЗУ и видеокарты AMD RDNA2/3/4 (8–16 ГБ VRAM)** на Windows 10/11 и Linux (Proton). Файлов игры в репозитории **нет** — нужна своя копия.

- **`main` (вы здесь) — готовая сборка для игроков:** уже собранный рантайм (`RAZDA4A_XEN.exe`), тёмный GUI-лаунчер (`RAZDA4A XEN Launcher.exe`), все нужные DLL и пресеты. Скачал ZIP, распаковал и запускаешь.
- **[`dev`](https://github.com/crossducking/RAZDA4A-XEN/tree/dev) — 100% полные исходники:** весь код рантайма на Rust, исходники `.NET 8 WPF` лаунчера, тесты и CI. Параноики, не доверяющие готовым `.exe`, и разработчики — вам в `dev`, собирайте всё с нуля сами, без обид.

## Быстрый старт

1. Скачайте [**`main.zip`**](https://github.com/crossducking/RAZDA4A-XEN/archive/refs/heads/main.zip) и распакуйте папку целиком (не вытаскивайте файлы по отдельности — папки `D3D12\`, `fidelityfx\` и `presets\` должны лежать рядом).
2. Запустите **`RAZDA4A XEN Launcher.exe`** *(требует [.NET 8 Desktop Runtime](https://dotnet.microsoft.com/en-us/download/dotnet/8.0))* **или** **`RAZDA4A XEN.bat`** *(работает из коробки без доп. установок)*. **Не** запускайте `.exe` игры напрямую.
3. Укажите в лаунчере свой распакованный `.exe` игры → один раз нажмите **Warm Shaders** → выберите профиль (после прогрева попробуйте **Wave 13 FPS**) → нажмите **Launch**.

Управление: **`F2`** или **`~`** — обзор мышью (`Esc` отпускает курсор), **`F3`** — оверлей FPS. Все 5 пресетов и запуск на Linux/Proton: [Как запускать](docs/ru/running.md).

## Что нового в Wave 13

- **Новый тёмный GUI-лаунчер v1 (`RAZDA4A XEN Launcher.exe`)**: мастер первого запуска, автодетект GPU / VRAM / Smart App Control, бейдж версии + проверка SHA-256 в один клик, кастомайзер с подсказками, прогрев шейдеров, бэкап сейвов и оффлайн-экспорт очищенных логов.
- **Моментальный запуск (Skip Intro)**: опциональная галка в лаунчере перематывает стартовые заставки без правки файлов игры и не трогает внутриигровые катсцены.
- **Живая плашка компиляции шейдеров на экране**: сама показывает `COMPILING SHADERS: N LEFT — PLEASE WAIT`, пока компилируются пайплайны, даже если F3-оверлей выключен.
- **Честный двойной HUD `NATIVE / FG`**: раздельно показывает нативный FPS и кадры с Frame Generation, чтобы всегда видеть реальную скорость рендера.
- **Плавнее открытый мир и выше стабильность**: меньше фризов в плотном городе, фиксы воды/листвы/краш-шейдеров, `.bat` без UTF-8 BOM, 8 ГБ Safe Mode и новый пресет **`Wave 13 FPS`**.

### Подтверждённые замеры (Нативный FPS отдельно от Frame Gen)

| Стенд | Нативный FPS (FG выкл.) | Отображаемый FPS (FSR FG 2x) | Примечание |
|---|---:|---:|---|
| **Ryzen 5 5600 + RX 9060 XT 16 ГБ** (16 ГБ RAM) | **15–18** *(13–16 в плотном городе 10k draw)* | **30–36** | Основной 6-ядерный стенд |
| **Ryzen 7 7800X3D + RX 9060 XT 16 ГБ** | **~31** | **62–63** | Эталонный 8-ядерный X3D |
| **Ryzen 5 5500X3D + RX 7600 8 ГБ** | **12.7** | **24.86** | Safe Mode (`presets\4_*`) |

Frame Generation удваивает только отображаемые кадры; нативный FPS не меняется. Полные таблицы по волнам: [Замеры](docs/ru/performance.md).

## Требования

- **GPU:** AMD RDNA2 / RDNA3 / RDNA4 (RX 6000 / 7000 / 9000, DX12 Ultimate + Mesh Shaders). NVIDIA, Intel Arc, RDNA1 и карты ≤4 ГБ здесь **не** поддерживаются *(форк сообщества для NVIDIA: [trustno1-coder/VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA))*.
- **CPU:** любой `x86-64-v3` процессор (AMD Zen 2–5 или Intel Haswell–Arrow Lake).
- **Память и диск:** 16 ГБ ОЗУ + NVMe/SATA SSD (HDD не поддерживается; при нехватке commit запустите `pagefile_16gb_ram.ps1`).
- **ОС:** Windows 10 / 11 или Linux через Proton / VKD3D-Proton.

> Windows Defender может ложно ругаться на неподписанные ZIP-архивы с GitHub. Всегда сверяйте контрольные суммы по [`SHA256SUMS.txt`](SHA256SUMS.txt) или собирайте сами из [`dev`](https://github.com/crossducking/RAZDA4A-XEN/tree/dev).

## Подробная документация

- [Как запускать, пресеты и Linux](docs/ru/running.md)
- [Замеры и таблицы производительности](docs/ru/performance.md)
- [FAQ, совместимость железа и решение проблем](docs/ru/faq-and-troubleshooting.md)
- [Технический список изменений (Wave 13 и история)](docs/ru/changelog.md)
- [Безопасность, контрольные суммы и сборка из исходников](docs/ru/security-and-build.md)

## Благодарности и лицензия

Производный проект от [VIctory](https://github.com/Marvisak/VIctory) (Marvisak) под лицензией **GPL-3.0-or-later** ([LICENSE](LICENSE)). Вклад сообщества: `nathanbzrr` (Safe Mode для 8 ГБ), авторы PR сообщества и [trustno1-coder/VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA).
