<p align="center">
  <a href="README.md">English</a> · <b>Русский</b>
</p>

# RAZDA4A XEN — Ветка разработки и исходников (`dev`)

> **Хочешь просто скачать и играть?** Готовая сборка с `.NET 8 WPF` GUI-лаунчером, DLL и пресетами лежит в ветке **[`main`](https://github.com/crossducking/RAZDA4A-XEN/tree/main)** ([скачать `main.zip`](https://github.com/crossducking/RAZDA4A-XEN/archive/refs/heads/main.zip)).
> Ветка **`dev`** содержит 100% исходного кода Rust-рантайма, WPF-лаунчера, тесты, CI и инженерные отчёты — для разработчиков и тех, кто предпочитает собирать всё сам.

## Структура репозитория

| Путь | Назначение |
|---|---|
| `apps/victory/` | Основной бинарь рантайма (`RAZDA4A_XEN.exe` / `victory.exe`) |
| `crates/victory-gpu/` | D3D12-слой трансляции, пулы записи команд (`thin`), дескрипторы, shadow copy-back, FSR 3.1.6 FG и FSR 4.1.2 ML, HUD/баннер |
| `crates/victory-hle/` | HLE-модули (`xmem`, `gameinput`, `bink` пропуск интро, `dsp`, потоки) |
| `crates/victory-formats/` | Консольные форматы текстур и буферов |
| `tools/launcher/` | `.NET 8 WPF` GUI-лаунчер (`RAZDA4A XEN Launcher.exe`, без внешних NuGet-зависимостей) |
| `xtask/` | Автопроверки: `agility` (D3D12 Agility SDK), `policy` (чистота ассетов/марок), `switches` (сверка флагов в доках) |
| `presets/`, `RAZDA4A XEN.bat`, `launcher_ui.ps1` | Резервный лаунчер и пресеты без `.NET` |
| `docs/` | Архитектура, политика ассетов, планы волн, правила README (`docs/README-RULES.md`) и отчёты замеров (`docs/reports/`) |

## Сборка из исходников (Wave 13)

### Требования
- **Windows 10/11 x64**
- **Rust MSVC toolchain** (см. `rust-toolchain.toml` — никогда не используйте `-gnu`)
- **`.NET 8 SDK`** (только для сборки `RAZDA4A XEN Launcher.exe`)

### 1. Сборка D3D12-рантайма (`victory.exe` -> `RAZDA4A_XEN.exe`)

```powershell
# Скачать Windows 10 D3D12 Agility SDK (один раз после клонирования)
cargo xtask agility

# Портативная release-сборка x86-64-v3 (AMD Zen 2-5 и Intel Haswell-Arrow Lake)
$env:RUSTFLAGS = "-C target-cpu=x86-64-v3"
cargo build --release --locked -p victory
```

Готовый бинарь: `target\release\victory.exe` (в ветке `main` публикуется как `RAZDA4A_XEN.exe`).

### 2. Сборка `.NET 8 WPF` GUI-лаунчера (`RAZDA4A XEN Launcher.exe`)

```powershell
dotnet publish tools\launcher\Razda4aXen.Launcher.csproj `
  -c Release -r win-x64 --self-contained false `
  -p:PublishSingleFile=true
```

### 3. Обязательные проверки перед коммитом / PR

```powershell
# Политика ассетов + синхронизация флагов в документации (ДОЛЖНЫ быть зелёными)
cargo test --offline --locked -p xtask
cargo xtask policy

# Точечные юнит-тесты
cargo test --offline --locked -p victory-formats --lib texture::
cargo test --offline --locked -p victory-hle --lib -- xmem:: gameinput::
cargo test --offline --locked -p victory-gpu --lib -- watch:: host::panel::tests tiles::tests::show_from
```

## Процесс разработки и правила

- **Один коммит = одно атомарное изменение.** Не смешивайте рефакторинг, оптимизации и сторонние правки в одном коммите.
- **Честные A/B-замеры:** всегда меряйте **Нативный FPS (FG выкл.)** отдельно от **Отображаемого FPS (FSR FG 2x)** на прогретом кэше шейдеров и фиксируйте вердикты в `docs/reports/checkpoint-NN.md`.
- **Чистый open-source:** запрещено коммитить файлы игры, заголовки SDK, личные пути и торговые марки — проверяется [`docs/asset-policy.md`](docs/asset-policy.md) и `cargo xtask policy`.
- **Раздельные README для `main` и `dev`:** никогда не копируйте README из `dev` в `main` и обратно; каждый пуш в `main` обязан синхронно обновлять игрокские EN/RU README, `WAVE.json`, `SHA256SUMS.txt` и `docs/{en,ru}/`. Полные правила: [`docs/README-RULES.md`](docs/README-RULES.md).
- **Инженерный мануал агентов:** [`AGENTS.md`](AGENTS.md).

## Ключевая документация

- [`docs/architecture.md`](docs/architecture.md) — архитектура рантайма и GPU-конвейера
- [`docs/asset-policy.md`](docs/asset-policy.md) — правила чистоты репозитория
- [`docs/README-RULES.md`](docs/README-RULES.md) — правила ведения README в `main` и `dev`
- [`docs/GUI-LAUNCHER-SPEC.md`](docs/GUI-LAUNCHER-SPEC.md) — спецификация WPF-лаунчера
- [`docs/reports/checkpoint-02.md`](docs/reports/checkpoint-02.md) — актуальные замеры и A/B-вердикты Wave 13

## Лицензия и благодарности

Производный проект от [VIctory](https://github.com/Marvisak/VIctory) (Marvisak) под лицензией **GPL-3.0-or-later** ([LICENSE](LICENSE)). Готовые релизные сборки публикуются в ветке [`main`](https://github.com/crossducking/RAZDA4A-XEN/tree/main).
