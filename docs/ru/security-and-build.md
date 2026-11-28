[English](../en/security-and-build.md) · **Русский**

# Безопасность, контрольные суммы и сборка из исходников

[Назад к README](../../README.ru.md)

## Ложные срабатывания антивируса и проверка хешей

Браузеры и Windows Defender ML регулярно ругаются на неподписанные GitHub-архивы с `.exe`, `.bat` и `.ps1` (часто как `Trojan:Script/Wacatac.H!ml`). **Не верьте неподписанным бинарям на слово** — сверяйте каждый `.exe` и `.dll` по [`SHA256SUMS.txt`](../../SHA256SUMS.txt) (или кнопкой **Verify SHA-256** прямо в лаунчере), либо собирайте всё с нуля из открытой ветки [`dev`](https://github.com/crossducking/RAZDA4A-XEN/tree/dev).

```powershell
# Проверка хешей скачанных бинарей по SHA256SUMS.txt
Get-FileHash .\RAZDA4A_XEN.exe, '.\RAZDA4A XEN Launcher.exe' -Algorithm SHA256
Get-Content .\SHA256SUMS.txt
```

Все актуальные контрольные суммы всегда хранятся в одном файле [`SHA256SUMS.txt`](../../SHA256SUMS.txt), а метаданные релиза — в [`WAVE.json`](../../WAVE.json).

## Собрать всё самостоятельно (ветка `dev`)

Полные исходники Rust-рантайма и `.NET 8 WPF` лаунчера лежат в ветке [`dev`](https://github.com/crossducking/RAZDA4A-XEN/tree/dev):

```powershell
git clone --branch dev https://github.com/crossducking/RAZDA4A-XEN.git
cd RAZDA4A-XEN

# 1. Рантайм (Rust MSVC)
cargo xtask agility
$env:RUSTFLAGS = "-C target-cpu=x86-64-v3"
cargo build --release --locked -p victory

# 2. GUI-лаунчер (.NET 8 SDK, опционально — RAZDA4A XEN.bat работает и без него)
dotnet publish tools\launcher\Razda4aXen.Launcher.csproj -c Release -r win-x64 --self-contained false -p:PublishSingleFile=true
```

Подробная документация по сборке, тестам и архитектуре — в [README ветки `dev`](https://github.com/crossducking/RAZDA4A-XEN/tree/dev).

## Ветки и лицензия

- **`main`** — готовая релизная сборка (рантайм, лаунчер, DLL, пресеты, хеши, документация для игроков).
- **`dev`** — 100% открытые исходники Rust + WPF, тесты, проверки `xtask`, CI и инженерная документация.

Производный проект от [VIctory](https://github.com/Marvisak/VIctory) (Marvisak) под лицензией **GPL-3.0-or-later** ([LICENSE](../../LICENSE)).

## Смотрите также

- [Как запускать, пресеты и Linux](running.md)
- [Замеры производительности](performance.md)
- [FAQ, совместимость железа и решение проблем](faq-and-troubleshooting.md)
- [Технический список изменений](changelog.md)
