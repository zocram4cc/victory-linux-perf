**English** · [Русский](../ru/changelog.md)

# Technical Changelog (Wave 13 & History)

[Back to README](../../README.md)

## Wave 13 (Current `main` Release)

### Launcher, UX & Branding
- **New `.NET 8 WPF` GUI Launcher v1 (`RAZDA4A XEN Launcher.exe`):** zero external NuGet dependencies, dark graphite theme with custom dark ComboBox template, First-Run Wizard, GPU/VRAM/RAM/pagefile/Smart App Control diagnostics, live Wave badge + SHA-256 verification against `SHA256SUMS.txt`, Customizer with inline descriptions, Warm Shaders runner, Save Backup/Restore, UAC Pagefile helper, and offline sanitized bug-report zip with preview.
- **Opt-in Startup Intro Skip (`VICTORY_SKIP_INTRO=1`):** fast-forwards startup Bink boot clips in memory (`BinkWait`/`BinkNextFrame` hook) and auto-disables once 3D gameplay rendering starts (`>= 200` draws/frame).
- **Automatic Live Shader Compilation Banner:** displays `COMPILING SHADERS: N LEFT — PLEASE WAIT` at the top of the viewport whenever PSO pipelines compile in the background, even with F3 HUD off, and auto-hides at `0`.
- **Dual `NATIVE / FG` F3 HUD & RAZDA4A XEN Branding:** separates native FPS from Frame Generation FPS in the overlay and window title.
- **BOM-free `.bat` scripts:** stripped UTF-8 BOM across all launcher and preset batch scripts (including `config.bat`).

### GPU Runtime, CPU & Stability
- **`canonical_placed` SRV/UAV canonicalization:** cut worst-case `heap_buffers` spikes **4.5×** (`136.8 ms` → `30.4 ms`).
- **`DirectSrvCache` + `SrvReadableCache` + `HostList::write_epoch()`:** faster descriptor lookups and cache epoch tracking.
- **Fused AVX2 `Shadow::take` + batched `card_changed_runs`:** faster CPU copy-back dirty scanning with lower parallel thresholds.
- **Lock-free `watch.rs` fast-path:** `PROTECTED.any` fast-path in `title_memory_written` and shared fast-path in `title_memory_allocated`.
- **Texture & Queue fixes:** console texture formats `189`, `190`, `191`; `ResourceMinLODClamp` preservation in `tiles.rs`; `tables_done` tracking on `submit_split`.
- **Community & Upstream integrations:** PR #1 (8 GB VRAM Safe Mode live-budget fit), PR #2 (wave32 water-tile fix), PR #3 (low-4 GiB & crash logging), plus 6 upstream shader correctness fixes.
- **New `Wave 13 FPS` preset (`presets\5_Wave13_FPS_Experimental.bat`):** `VICTORY_THIN_THREADS=6`, `VICTORY_WC_KEEP_STORES=1`, `VICTORY_HEAP_RECHECK=0`, `VICTORY_PIPELINE_WAIT_MS=16`, `VICTORY_LANE_CORE=1`.

## Wave 11 & Earlier Highlights

- **Foliage, trees & props fixed:** eliminated `372–575` forced-`NULL` unaligned raw buffer views/frame in `LIST_VIEWS` + `SW_64KB_D` layout handling.
- **Portable `x86-64-v3` binary:** full AVX2/BMI2/FMA across AMD Zen 2–5 and Intel Haswell–Arrow Lake CPUs.
- **Presentation & Upscaling:** 3-slot RGBA8 `HUDLessColor` capture for FSR 3.1.6 FG, tearing swapchain, native AMD FSR 4.1.2 ML upscaling (FSR 3.1 fallback), `5000 ms` compute wait (character faces fix), RDNA4 crash-shader shield (`240cb516c1af0bc3`), bundled Agility SDK 620 `D3D12Core.dll` for Windows 10.
- **16 GB RAM OOM defense:** bounded preludes, immediate `recycle_landed`, proactive `emergency_reclaim`, dynamic DXGI VRAM budgets (8/12/16/24 GB), and optional NVMe file-backed physical pages (`VICTORY_FILE_PHYSICAL`).

## See Also

- [How to Run, Presets & Linux](running.md)
- [Performance & Benchmarks](performance.md)
- [FAQ, Hardware & Troubleshooting](faq-and-troubleshooting.md)
- [Security, Checksums & Build from Source](security-and-build.md)
