**English** · [Русский](../ru/faq-and-troubleshooting.md)

# FAQ, Hardware Compatibility & Troubleshooting (Wave 13)

[Back to README](../../README.md)

## Hardware Compatibility

| Component | Support Status in Wave 13 |
|---|---|
| **AMD GPUs** | **RDNA2 / RDNA3 / RDNA4** (RX 6000 / 7000 / 9000). Requires DX12 Ultimate + hardware Mesh Shaders. |
| **NVIDIA GPUs** | **Not supported in this build.** Non-AMD adapters black-screen or crash. Use the community NVIDIA fork: [`trustno1-coder/VIctory-NVIDIA`](https://github.com/trustno1-coder/VIctory-NVIDIA). |
| **Intel Arc / RDNA1 / GTX 10/16** | **Not supported** (missing required features or unsupported driver path). |
| **CPUs** | **Any `x86-64-v3` CPU** (AMD Zen 2–5 and Intel Haswell–Arrow Lake). Intel CPU + AMD GPU is fully supported. |
| **8–12 GB VRAM** | **Supported via Safe Mode** (`presets\4_Safe_Mode_8GB_12GB_VRAM.bat`, auto-selected on 8 GB GPUs). Verified on RX 7600 (12.7 native / 24.86 FG) and RX 6600. **≤6 GB:** unsupported. |
| **16 GB RAM / Storage** | **16 GB RAM supported on NVMe/SATA SSD** with a 24–32 GB pagefile (`pagefile_16gb_ram.ps1`) or preset `1_Low_Commit_NVMe_16GB.bat`. **HDD:** not supported. |

## FAQ

- **Are game files included?** No. Bring your own unpacked copy. No leaked GDK is needed.
- **Is Ray Tracing enabled?** No. Ray tracing is disabled while core CPU bottlenecks and native 30 FPS stability are being improved.
- **Do I need `.NET 8 Desktop Runtime`?** Only for `RAZDA4A XEN Launcher.exe`. If you don't want to install `.NET 8`, run `RAZDA4A XEN.bat` — it has zero external dependencies and exposes the same runtime profiles.
- **Does Skip Intro modify my game files?** No. `VICTORY_SKIP_INTRO=1` fast-forwards startup Bink boot videos in memory and turns itself off automatically once 3D rendering begins.

## Troubleshooting

- **Heavy stutter on first launch:** The first session compiles shader pipelines on the fly (you will see the live `COMPILING SHADERS: N LEFT — PLEASE WAIT` banner at the top of the screen). Quit once loaded, run **Warm Shaders** (`warm_shaders.bat`) once, and relaunch.
- **Windows Defender / Smart App Control blocks the ZIP or `.exe`:** Unsigned open-source binaries commonly trigger ML false positives (`Trojan:Script/Wacatac.H!ml`). Verify hashes against [`SHA256SUMS.txt`](../../SHA256SUMS.txt) or build cleanly from [`dev`](https://github.com/crossducking/RAZDA4A-XEN/tree/dev). See [Security & Build](security-and-build.md).
- **Game stops with "DLL was not found":** You launched the game `.exe` directly. Always launch via `RAZDA4A XEN Launcher.exe` or `RAZDA4A XEN.bat` from the intact unpacked folder.
- **Linux stuck at ~1 FPS or blank screen:** Launch via `launch_linux_proton.sh` so the bundled Windows 10 `D3D12Core.dll` does not override `vkd3d-proton`.
- **Where to send bug reports:** Click **Export Logs** in the launcher (or run `collect_logs.bat`) to generate a sanitized report with personal paths stripped, then attach it to [GitHub Issues](https://github.com/crossducking/RAZDA4A-XEN/issues).

## Known Limits (Wave 13)

- Heavy 10k+ draw dense city scenes are still CPU-bound on 6-core chips (~13–16 native FPS with occasional micro-stutters; active Wave 14 optimization target on `dev`).
- Ray tracing stays OFF in Wave 13.
- Occasional local lighting quirks can still appear near specific indoor props on some driver/cache states.

## See Also

- [How to Run, Presets & Linux](running.md)
- [Performance & Benchmarks](performance.md)
- [Technical Changelog](changelog.md)
- [Security, Checksums & Build from Source](security-and-build.md)
