**English** · [Русский](../ru/performance.md)

# Performance & Benchmarks (Wave 13)

[Back to README](../../README.md)

All benchmarks strictly separate **Native FPS (Frame Generation OFF)** from **Displayed FPS (FSR 3.1.6 Frame Gen 2x)**. Frame Generation smooths visual output only; native rendering speed determines input latency and real frame pacing.

## 1. Main 6-Core Bench — Wave 13 (16 GB RAM / 16 GB VRAM)

**Hardware:** AMD Ryzen 5 5600 (6C/12T), Radeon RX 9060 XT 16 GB (RDNA4), 16 GB DDR4, NVMe SSD, Windows 10 (19045), 1080p Series S, RT OFF, warm shader cache.

| Scene / Configuration | Native FPS (med / max) | Draws/frame (med / max) | GPU Busy / Idle | `heap_buffers` max | Displayed FPS (FG 2x) |
|---|---:|---:|---:|---:|---:|
| Open World — Wave 13 Stage D (`Wave 13 FPS`) | **15.8 / 18.1** | 4,149 / 11,307 | 60% / 24.5 ms | 136.8 ms | **30–36** |
| Heavy Open World — Wave 13 Stage D+1 (`THIN_THREADS=6`) | **14.7 / 15.5** | 8,437 / 14,109 | **75% / 16.9 ms** | **31.3 ms** | **29–31** |
| Monster Dense City — Wave 13 Release (`main`) | **12.9 / 15.9** | **10,070 / 12,701** | 67% / 22.9 ms | 48.0 ms | **26–32** |

Key Wave 13 wins over Wave 11 on the same 6-core bench:
- `heap_buffers` worst-case spikes dropped **4.5×** (`136.8 ms` → `30.4–31.3 ms`) via `canonical_placed`.
- Holds ~15 native FPS even at **2× higher draw counts** (`8.4k–10k+` draws/frame) while pushing GPU utilization up to `75%`.
- `0` VRAM refusals, `0` OOM crashes, instant startup with opt-in `VICTORY_SKIP_INTRO=1`.

## 2. Reference 8-Core X3D Bench

**Hardware:** AMD Ryzen 7 7800X3D + Radeon RX 9060 XT 16 GB.

| Mode | FPS |
|---|---:|
| **Native (FG OFF)** | **~31** |
| **Displayed (FSR FG 2x)** | **62–63** |

## 3. 8 GB VRAM Safe Mode (PR #1 by `nathanbzrr`)

**Hardware:** AMD Ryzen 5 5500X3D, Radeon RX 7600 8 GB, 32 GB DDR4, Windows 11, 1080p, `presets\4_Safe_Mode_8GB_12GB_VRAM.bat`, 180 s continuous run.

| Metric | Before 8 GB Fit | Safe Mode |
|---|---:|---:|
| **Native FPS (FG OFF equiv.)** | 3.67 | **12.7** |
| **Displayed FPS (FSR FG 2x)** | 7.32 | **24.86** |
| Frame time | p99 1047.30 ms | mean 79.01 ms, p50 68.90 ms, p99 **242.26 ms** |
| VRAM peak | 6548 MB | **6169 MB** (live budget 5934–5981 MB, `0` errors, `0` OOM) |

## See Also

- [How to Run, Presets & Linux](running.md)
- [FAQ, Hardware & Troubleshooting](faq-and-troubleshooting.md)
- [Technical Changelog](changelog.md)
- [Security, Checksums & Build from Source](security-and-build.md)
