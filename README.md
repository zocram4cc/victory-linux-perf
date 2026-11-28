<p align="center">
  <span style="font-size:64px">🦋</span>
</p>

<h1 align="center">RAZDA4A XEN</h1>

<p align="center">
  Open-source Direct3D 12 runtime &amp; GUI launcher for AMD RDNA2+.<br>
  <b>Wave 13</b> · <b>15–18 native / 30–36 FG</b> (Ryzen 5 5600) · <b>~31 native / 62–63 FG</b> (Ryzen 7 7800X3D)
</p>

<p align="center">
  <img alt="Release: Wave 13" src="https://img.shields.io/badge/release-Wave%2013-2ea44f">
  <a href="https://github.com/crossducking/RAZDA4A-XEN/archive/refs/heads/main.zip"><img alt="Download main ZIP" src="https://img.shields.io/badge/download-main%20ZIP-0969da"></a>
  <a href="https://github.com/crossducking/RAZDA4A-XEN/tree/dev"><img alt="Source code on dev" src="https://img.shields.io/badge/source-dev%20branch-6f42c1"></a>
  <a href="LICENSE"><img alt="License GPL-3.0-or-later" src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue"></a>
</p>

<p align="center">
  <b>English</b> · <a href="README.ru.md">Русский</a>
</p>

## About & Branch Guide (`main` vs `dev`)

**RAZDA4A XEN** is an open-source Direct3D 12 compatibility runtime and desktop launcher tuned for **6-core CPUs, 16 GB RAM, and 8–16 GB AMD RDNA2/3/4 GPUs** on Windows 10/11 and Linux (Proton). This repository contains **no game files** — you must supply your own copy.

- **`main` (you are here) — Ready-to-play release:** prebuilt runtime (`RAZDA4A_XEN.exe`), GUI launcher (`RAZDA4A XEN Launcher.exe`), required DLLs, and presets. Download, unpack, play.
- **[`dev`](https://github.com/crossducking/RAZDA4A-XEN/tree/dev) — 100% full source code:** full Rust runtime + `.NET 8 WPF` launcher sources, tests, and CI. Don't trust prebuilt `.exe` files or want to inspect/hack the code? Grab `dev` and compile everything yourself — no hard feelings.

## Quick Start

1. Download [**`main.zip`**](https://github.com/crossducking/RAZDA4A-XEN/archive/refs/heads/main.zip) and extract the entire folder (keep `D3D12\`, `fidelityfx\`, and `presets\` intact).
2. Run **`RAZDA4A XEN Launcher.exe`** *(requires [.NET 8 Desktop Runtime](https://dotnet.microsoft.com/en-us/download/dotnet/8.0))* **or** **`RAZDA4A XEN.bat`** *(zero prerequisites)*. Do **not** launch your game `.exe` directly.
3. Point the launcher to your unpacked game `.exe`, run **Warm Shaders** once, pick a profile (try **Wave 13 FPS** after warming), and hit **Launch**.

Controls: **`F2`** or **`~`** toggles mouse-look (`Esc` unlocks cursor), **`F3`** toggles the FPS HUD. Linux / Proton steps & all 5 presets: [How to Run](docs/en/running.md).

## What's New in Wave 13

- **New Dark GUI Launcher v1 (`RAZDA4A XEN Launcher.exe`)**: First-Run Wizard, automatic GPU / VRAM / Smart App Control checks, Wave badge + one-click SHA-256 verification, live Customizer, Warm Shaders runner, Save Backup/Restore, and offline sanitized bug-report export.
- **Instant Launch (Skip Intro)**: opt-in checkbox skips startup boot videos cleanly without touching game files or in-game cutscenes.
- **Live Shader Compilation Banner**: automatically displays `COMPILING SHADERS: N LEFT — PLEASE WAIT` while pipelines compile in the background, even with the F3 HUD off.
- **Honest Dual `NATIVE / FG` HUD**: shows native FPS and Frame Generation FPS side-by-side so you always see real rendering performance.
- **Faster Open World & Cleaner Stability**: fewer hitches in heavy city zones, fixed water/foliage/crash shaders, BOM-free `.bat` scripts, 8 GB VRAM Safe Mode, and the new **`Wave 13 FPS`** preset.

### Measured Performance (Native FPS vs. Frame Gen)

| Test Bench | Native FPS (FG OFF) | Displayed FPS (FSR FG 2x) | Notes |
|---|---:|---:|---|
| **Ryzen 5 5600 + RX 9060 XT 16 GB** (16 GB RAM) | **15–18** *(13–16 in 10k-draw city)* | **30–36** | Main 6-core target bench |
| **Ryzen 7 7800X3D + RX 9060 XT 16 GB** | **~31** | **62–63** | 8-core X3D reference |
| **Ryzen 5 5500X3D + RX 7600 8 GB** | **12.7** | **24.86** | Safe Mode (`presets\4_*`) |

Frame Generation doubles displayed frames only; native FPS is unchanged. Full wave tables: [Performance](docs/en/performance.md).

## Requirements

- **GPU:** AMD RDNA2 / RDNA3 / RDNA4 (RX 6000 / 7000 / 9000, DX12 Ultimate + Mesh Shaders). NVIDIA, Intel Arc, RDNA1, and ≤4 GB cards are **not** supported here *(NVIDIA community fork: [trustno1-coder/VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA))*.
- **CPU:** Any `x86-64-v3` CPU (AMD Zen 2–5 or Intel Haswell–Arrow Lake).
- **RAM & Storage:** 16 GB RAM + NVMe/SATA SSD (HDD unsupported; tight commit → `pagefile_16gb_ram.ps1`).
- **OS:** Windows 10 / 11 or Linux via Proton / VKD3D-Proton.

> Windows Defender may flag unsigned GitHub ZIPs as a false positive. Always verify hashes against [`SHA256SUMS.txt`](SHA256SUMS.txt) or build from [`dev`](https://github.com/crossducking/RAZDA4A-XEN/tree/dev).

## Documentation

- [How to Run, Presets & Linux](docs/en/running.md)
- [Performance & Benchmarks](docs/en/performance.md)
- [FAQ, Hardware & Troubleshooting](docs/en/faq-and-troubleshooting.md)
- [Technical Changelog (Wave 13 & History)](docs/en/changelog.md)
- [Security, Checksums & Build from Source](docs/en/security-and-build.md)

## Credits & License

Derived from [VIctory](https://github.com/Marvisak/VIctory) by Marvisak under **GPL-3.0-or-later** ([LICENSE](LICENSE)). Community contributions: `nathanbzrr` (8 GB Safe Mode), community PR authors, and [trustno1-coder/VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA).
