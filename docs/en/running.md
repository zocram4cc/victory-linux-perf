**English** · [Русский](../ru/running.md)

# How to Run, Presets & Linux (Wave 13)

[Back to README](../../README.md)

No game files are included in this repository. Always start the game through the RAZDA4A XEN launcher — never double-click your game `.exe` directly (Windows will complain about missing console DLLs that only the runtime supplies).

## Windows Launchers

| Launcher | Requirements | Features |
|---|---|---|
| **`RAZDA4A XEN Launcher.exe`** *(recommended)* | [.NET 8 Desktop Runtime](https://dotnet.microsoft.com/en-us/download/dotnet/8.0) | First-Run Wizard, hardware & Smart App Control detection, Wave badge + SHA-256 verification, live Customizer, **Skip Intro** toggle, Warm Shaders, Save Backup/Restore, Pagefile helper, sanitized Bug Report zip |
| **`RAZDA4A XEN.bat`** *(fallback)* | None (built-in PowerShell) | Classic GUI launcher (`launcher_ui.ps1`), profile selector, Frame Generation toggle, Skip Intro checkbox, Warm Shaders & Export Logs |
| **`RAZDA4A XEN.bat --no-gui`** | `config.bat` configured | Headless CLI mode for third-party frontends |

Keep the entire extracted archive together (`D3D12\`, `fidelityfx\`, `presets\`, `RAZDA4A_XEN.exe`, `RAZDA4A XEN Launcher.exe`).

## Step-by-Step (Windows)

1. Extract `main.zip` to a fast SSD path (e.g. `D:\RAZDA4A-XEN\`).
2. Start **`RAZDA4A XEN Launcher.exe`** (or **`RAZDA4A XEN.bat`**) and select your unpacked **`your_executable.exe`**.
3. Run your first session briefly, close it, then click **Warm Shaders** (or run `warm_shaders.bat`) once to pre-compile encountered shader pipelines across 6 workers.
4. Pick a profile (see below), optionally enable **Skip Startup Intro** (`VICTORY_SKIP_INTRO=1`), and click **Launch**.

**Controls:** **`F2`** or **`~`** toggles mouse-look (`Esc` releases cursor), **`F3`** toggles the dual `NATIVE / FG` FPS HUD.

## Profiles & Presets

| File | Profile | Best For |
|---|---|---|
| `RAZDA4A XEN Launcher.exe` / `RAZDA4A XEN.bat` | **Balanced** (default) | General 12–16 GB VRAM play; auto-switches to Safe Mode on 8 GB cards |
| `presets\1_Low_Commit_NVMe_16GB.bat` | **Low-Commit NVMe** | 16 GB RAM with tight Windows pagefile (NVMe file-backed pages) |
| `presets\2_Max_FPS_Experimental_CBV.bat` | **Experimental CBV** | Balanced + experimental in-place constant buffers (`VICTORY_PORT_CBV=1`) |
| `presets\3_Native_No_FG_Zero_Latency.bat` | **Native (No FG)** | Pure native rendering, Frame Generation OFF, lowest input latency |
| `presets\4_Safe_Mode_8GB_12GB_VRAM.bat` | **Safe Mode (8–12 GB)** | 8–12 GB VRAM cards (`65%` texture room / `2048 MB` targets / `768 MB` card buffers) |
| `presets\5_Wave13_FPS_Experimental.bat` | **Wave 13 FPS** | Highest open-world smoothness after warming shaders (`THIN_THREADS=6`, `HEAP_RECHECK=0`, `PIPELINE_WAIT_MS=16`, `LANE_CORE=1`) |

### Helper Utilities

- `warm_shaders.bat` — pre-compiles recorded shader pipelines (`--used --jobs 6`).
- `collect_logs.bat` — creates a sanitized `logs\bug_report_*.txt` (personal paths stripped) for GitHub Issues.
- `pagefile_16gb_ram.ps1` — configures a 24–32 GB SSD pagefile for 16 GB RAM machines.
- `backup_saves.bat` — backs up your `data\` folder.

## Linux (Proton / Wine / VKD3D-Proton)

1. Install **Proton Experimental / GE-Proton** (via `umu-run`, Steam, or Lutris) with **Mesa RADV** on an AMD RDNA2+ GPU.
2. Run `launch_linux_proton.sh` — it automatically sets `WINEDLLOVERRIDES="d3d12,d3d12core=n"` so the bundled Windows 10 `D3D12Core.dll` does not shadow `vkd3d-proton`:

```bash
chmod +x launch_linux_proton.sh
GAME_DIR="/path/to/unpacked" \
GAME_EXE="/path/to/unpacked/your_executable.exe" \
RUNNER="umu-run" \
XEN_PROFILE="safe" \
XEN_FRAMEGEN="0" \
./launch_linux_proton.sh
```

Logs are written to `logs/last_run.log`. Use `XEN_PROFILE=balanced` on 12–16+ GB VRAM GPUs.

## See Also

- [Performance & Benchmarks](performance.md)
- [FAQ, Hardware & Troubleshooting](faq-and-troubleshooting.md)
- [Technical Changelog](changelog.md)
- [Security, Checksums & Build from Source](security-and-build.md)
