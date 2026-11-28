<p align="center">
  <b>English</b> · <a href="README.ru.md">Русский</a>
</p>

# RAZDA4A XEN — Developer & Source Branch (`dev`)

> **Just want to play?** Ready-to-run binaries, the `.NET 8 WPF` GUI launcher, DLLs, and presets live on **[`main`](https://github.com/crossducking/RAZDA4A-XEN/tree/main)** ([Download `main.zip`](https://github.com/crossducking/RAZDA4A-XEN/archive/refs/heads/main.zip)).
> This **`dev`** branch holds 100% of the open-source Rust runtime, WPF launcher source code, tests, CI, and engineering reports for developers and self-builders.

## Repository Layout

| Path | Role |
|---|---|
| `apps/victory/` | Main runtime executable (`RAZDA4A_XEN.exe` / `victory.exe`) |
| `crates/victory-gpu/` | D3D12 translation layer, command-list workers (`thin`), descriptors, shadow copy-back, FSR 3.1.6 FG & FSR 4.1.2 ML, HUD/banner |
| `crates/victory-hle/` | Console HLE (`xmem`, `gameinput`, `bink` skip-intro hook, `dsp`, threading) |
| `crates/victory-formats/` | Console texture & buffer format layouts |
| `tools/launcher/` | `.NET 8 WPF` GUI launcher (`RAZDA4A XEN Launcher.exe`, zero external NuGet dependencies) |
| `xtask/` | Build & CI guards: `agility` (D3D12 Agility SDK), `policy` (asset/trademark guard), `switches` (doc/code switch sync) |
| `presets/`, `RAZDA4A XEN.bat`, `launcher_ui.ps1` | Zero-prerequisite fallback batch/PowerShell launcher & profiles |
| `docs/` | Architecture, asset policy, Wave plans, README governance (`docs/README-RULES.md`), and benchmark checkpoints (`docs/reports/`) |

## Building from Source (Wave 13)

### Prerequisites
- **Windows 10/11 x64**
- **Rust MSVC toolchain** (see `rust-toolchain.toml` — never use `-gnu`)
- **`.NET 8 SDK`** (only required if building `RAZDA4A XEN Launcher.exe`)

### 1. Build the D3D12 Runtime (`victory.exe` -> `RAZDA4A_XEN.exe`)

```powershell
# Fetch Windows 10 D3D12 Agility SDK (once per fresh checkout)
cargo xtask agility

# Portable x86-64-v3 release build (AMD Zen 2-5 & Intel Haswell-Arrow Lake)
$env:RUSTFLAGS = "-C target-cpu=x86-64-v3"
cargo build --release --locked -p victory
```

Output binary: `target\release\victory.exe` (shipped on `main` as `RAZDA4A_XEN.exe`).

### 2. Build the `.NET 8 WPF` GUI Launcher (`RAZDA4A XEN Launcher.exe`)

```powershell
dotnet publish tools\launcher\Razda4aXen.Launcher.csproj `
  -c Release -r win-x64 --self-contained false `
  -p:PublishSingleFile=true
```

### 3. Mandatory Verification Checks

```powershell
# Asset policy + switch documentation sync (MUST pass before every commit/PR)
cargo test --offline --locked -p xtask
cargo xtask policy

# Targeted unit tests
cargo test --offline --locked -p victory-formats --lib texture::
cargo test --offline --locked -p victory-hle --lib -- xmem:: gameinput::
cargo test --offline --locked -p victory-gpu --lib -- watch:: host::panel::tests tiles::tests::show_from
```

## Development Workflow & Rules

- **One commit = one atomic change.** Never mix refactoring, optimization, and unrelated fixes in one commit.
- **Honest A/B benchmarking:** Always measure **Native FPS (FG OFF)** separately from **Displayed FPS (FSR FG 2x)** on identical warm-cache runs and record verdicts in `docs/reports/checkpoint-NN.md`.
- **Zero proprietary content:** Never commit game files, SDK headers, personal paths, or trademarked game/studio names — enforced by [`docs/asset-policy.md`](docs/asset-policy.md) and `cargo xtask policy`.
- **Separate `main` vs `dev` READMEs:** Never copy `dev` README onto `main` or vice-versa; every push to `main` must update the user-facing EN/RU READMEs, `WAVE.json`, `SHA256SUMS.txt`, and `docs/{en,ru}/`. Full rules: [`docs/README-RULES.md`](docs/README-RULES.md).
- **Agent engineering manual:** [`AGENTS.md`](AGENTS.md).

## Key Engineering Docs

- [`docs/architecture.md`](docs/architecture.md) — runtime & GPU pipeline architecture
- [`docs/asset-policy.md`](docs/asset-policy.md) — strict clean-room repository rules
- [`docs/README-RULES.md`](docs/README-RULES.md) — README governance for `main` and `dev`
- [`docs/GUI-LAUNCHER-SPEC.md`](docs/GUI-LAUNCHER-SPEC.md) — WPF launcher design & safety contract
- [`docs/reports/checkpoint-02.md`](docs/reports/checkpoint-02.md) — latest Wave 13 benchmarks & A/B verdicts

## License & Credits

Derived from [VIctory](https://github.com/Marvisak/VIctory) by Marvisak under **GPL-3.0-or-later** ([LICENSE](LICENSE)). Ready-to-run releases ship on [`main`](https://github.com/crossducking/RAZDA4A-XEN/tree/main).
