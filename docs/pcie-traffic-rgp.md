# PCIe traffic per frame, measured with RGP (2026-11-30)

Captures of the open world on the reference box (RX 6900 XT, PCIe 3.0 x16, Ryzen 7 5800X3D), with the write-combined pool of physical pages on the card (`VICTORY_PHYSICAL_TO_CARD=1`) and the Series S play settings. The analysis below is reproduced as written by the analyst, with machine paths replaced by placeholders; where it addresses "you" or "your context" (the requester), it means the person who asked for it. A review follows it.

# RGP p6 report: where the remaining PCIe bytes come from (frame26351, frame27727)

Captures: `<captures>/victory.exe_2026.11.30_09.38.19_frame26351.rgp` (c1, viewer "Frame 26350") and `<captures>/..._09.39.10_frame27727.rgp` (c2, viewer "Frame 27726"), RGP 2.7.1, Vulkan, RX 6900 XT (NAVI21, 2569 MHz shader clock, 16 GB GDDR6 512 GB/s, 128 MB Infinity Cache; `p6a-60-system-info.png`), Ryzen 7 5800X3D, instruction tracing on, SPM counters on.
Baseline re-read the same way: `<captures>/victory.exe_2026.11.29_18.09.13_frame43011.rgp` (b1).
All screenshots, CSVs and evidence crops are under `<shots>/` (file names below are relative to it).

Tags: **[fact]** = read from a named screenshot/CSV (OCR of RGP tooltips, spot-checked by eye); **[inference]** = my interpretation. MB = 10^6 bytes.

## 1. Answer

1. **[fact]** GPU-visible PCIe traffic did not go down after the pool move: **200.08 MB (c1) / 187.74 MB (c2)** per frame vs **194.35 MB** for old frame 43011 re-read here (notes: 194/230/469). Local video memory 2.09/2.12 GB (notes ~2.0), fetch 7.35/7.39 GB, write 0.62 GB. (`p6a-04-select-all.png`, `p6b-04-select-all.png`, `base-43011/10-counters-whole-frame.png`)
2. **[fact]** The bytes are bursts at the link ceiling, not a smear: per 224-241 us bin the rate reaches 13-14.8 GB/s. Bins at >=8 GB/s last 12.56 ms (c1) / 12.10 ms (c2) and hold 71.7% / 71.4% of the frame's PCIe bytes; bins at >=6 GB/s last 15.70 / 15.24 ms and hold 82.8% / 83.2%. The last ~12 ms of each frame is nearly PCIe-free (1.09 / 1.14 GB/s). (`data-c1/c1_fine_bins_241us.csv`, `data-c2/c2_fine_bins_224us.csv`, `p6-pcie-timeline-both.png`)
3. **[fact]** 75% of the bytes sit in 8 (c1) / 10 (c2) episodes of >=8 GB/s (14.0 ms / 13.2 ms). Biggest: one mesh-shader RenderPass of ~4.8 ms with **25.5% of the frame's PCIe in both captures** (c1 E3 12.41-17.24 ms, 51.1 MB; c2 E4 6.54-11.25 ms, 47.9 MB), then a compute-dispatch group (c1 E2 30.5 MB; c2 E1-E3 27.8 MB), and a ~1.5 ms mesh-draw stall (c1 E6 17.6 MB; c2 E9 19.3 MB).
4. **[fact]** By event type: bins where only mesh draws run carry **57.2% / 67.1%** of the bytes, dispatch-only bins 18.9% / 16.2%. Copies: bins with any copy event visible hold at most **8.6% / 8.3%** (upper bound) and run at a lower average rate (4.2 / 1.4 GB/s vs 7.9 / 5.9 GB/s without copies); windows containing only copy events carry 0.15 / 0.14 MB.
5. **[inference]** The bytes are **shader reads from system memory by mesh/task shaders and compute kernels**, not copies. Support: in the saturated windows waves live 10x longer (wave-weighted mean 54 / 45 us vs 4.6 / 5.1 us in the PCIe-free tail), wave throughput is 8x lower (14-16 vs 118-127 waves/us) and VRAM fetch is 84 / 83 GB/s vs 389 / 406 GB/s; in the ~1.5 ms stalls only 105-136 waves pull 17-20 MB (130-160 KB per wave), and the bytes in each stall draw's span divided by its duration is 12.3-12.8 GB/s, the link rate.
6. **[inference]** Card time: ~15.5 ms of the 35.5-37.9 ms of non-empty GPU time (41-43%) is spent in bins at >=6 GB/s; PCIe link-busy time for the whole frame is ~14-16 ms (bytes / 13.2 GB/s = 15.2 / 14.2 ms). That is the ceiling of what moving these bytes to VRAM can save per frame. The 1.8 ms you gained is consistent with the moved pool being a minor part of the GPU-seen PCIe bytes.

## 2. Per-frame counters vs baseline

| metric | notes 43011 | notes 43677 | notes 44467 | **b1 43011 re-read** | **c1 frame26351** | **c2 frame27727** |
|---|---|---|---|---|---|---|
| RGP frame duration (us) | - | - | - | 63,205.100 | 43,368.750 | 71,850.990 |
| GPU idle (RGP) | - | - | - | 39.30% | 17.95% | 16.22% |
| busy = duration x (1-idle) | 38.1 ms | 41.3 ms | 82.9 ms | 38.37 ms | 35.58 ms | 60.20 ms (see note) |
| SQTT profile length (Wavefront timeline) | - | - | - | 62.78 ms | 42.97 ms | 40.42 ms |
| bins with zero waves | - | - | - | 2.78 ms (+~18 ms near-empty start) | 5.07 ms | 4.93 ms |
| RGP bound verdict | - | - | - | "CPU bound" | "CPU bound" | "CPU bound" |
| profiling overhead (video memory) | - | - | - | 230.65 MB (3.76 GB/s) | 218.94 MB (5.22 GB/s) | 217.11 MB (5.50 GB/s) |
| queue submissions (gfx + compute) | - | - | - | 109 (61+48) | 34 (33+1) | 36 (33+3) |
| command buffers (gfx + compute) | - | - | - | 360 (312+48) | 275 (274+1) | 277 (274+3) |
| sync primitives (waits/signals) | - | - | - | 17 (7/10) | 13 (5/8) | 13 (5/8) |
| events | - | - | - | 14,064 | 10,812 | 10,713 |
| **PCIe bytes** | 194 MB | 230 MB | 469 MB | **194.35 MB** | **200.08 MB** | **187.74 MB** |
| local video memory bytes | ~2.0 GB | ~2.0 GB | ~2.0 GB | 1.974 GB | 2.089 GB | 2.124 GB |
| fetch size | - | - | - | 7.410 GB | 7.349 GB | 7.391 GB |
| write size | - | - | - | 0.583 GB | 0.619 GB | 0.619 GB |
| waves | - | - | - | 2,470,860 | 2,055,973 | 2,082,053 |
| mean wave duration | 8.1 us | 10.0 us | 23.3 us | 7.868 us | 8.097 us | 7.799 us |
| median / max wave (us) | - | - | - | 1.966 / 774.861 | 2.256 / 1,400.751 | 2.235 / 1,149.562 |
| wave mix CS / PrimS / PS | - | - | - | 42.5 / 3.8 / 53.7% | 51.3 / 5.7 / 43.0% | 50.5 / 5.4 / 44.1% |

Sources **[fact]**: c1 `p6a-01b-summary-crop.png`, `p6a-02c-eventstats-crop.png`, `p6a-04-select-all.png`; c2 `p6b-02b-summary-crop.png`, `p6b-02c-eventstats-crop.png`, `p6b-04-select-all.png`; b1 `base-43011/02-frame-summary-scrolled.png`, `base-43011/10-counters-whole-frame.png`. Notes columns are from the task context only.

Event mix **[fact]** (b1 / c1 / c2): DrawMeshTasksIndirectEXT 3,461 / 3,703 / 3,692; PipelineBarrier 2,210 / 1,832 / 1,845; DrawMeshTasksEXT 1,686 / 1,485 / 1,412; DispatchIndirect 2,007 / 1,286 / 1,285; Dispatch 1,344 / 1,076 / 1,065; CopyImage 489 / 471 / 471; CopyBufferToImage 1,747 / in "Other" / in "Other"; DrawIndexedIndirect - / 368 / 369; Other 1,120 / 591 / 574.

Notes on the table:
- "busy" definition: duration x (1-idle) reproduces the notes' 38.1 ms for 43011 within 0.7% (38.37 ms) **[fact]**, so I used it for c1/c2. For c2 it gives 60.2 ms, longer than c2's own 40.42 ms SQTT timeline, so c2's RGP frame duration (71.85 ms) includes ~31 ms outside the profiled GPU timeline **[inference]**; for card-time comparisons use the SQTT numbers (non-empty time: c1 37.9 ms, c2 35.5 ms).
- RGP says "CPU bound" for all three because idle > 5% **[fact]**; that label does not contradict the PCIe stalls, which are GPU-busy time.
- Whole-frame aggregates depend slightly on the drag extent: the script re-read of c1 (`script-test-c1/counters.json`, 99.61% of the profile) gave PCIe 200,083,680 B, fetch 7.405 GB, mean wave 7.988 us vs 200,082,592 B / 7.349 GB / 8.097 us from the 99.50% selection. PCIe is robust (<0.001%); mean wave moves ~1.4%. The notes' 8.1 us for 43011 vs 7.868 us here is the same kind of selection difference **[inference]**.
- Bin sums reproduce the whole-frame PCIe: c1 coarse 45 bins 200,082,464 vs 200,082,592 B; c2 180 bins 187,744,576 vs 187,744,416 B; b1 46 bins 194,635,296 vs 194,353,792 B (+0.14%) **[fact]**.
- Queue structure **[fact]**: every draw/dispatch in the Most expensive events / Event timing panes is "Queue index 0" (graphics); the Async compute lane of the Wavefront occupancy graph is empty in c1 and c2 (`p6a-03-events.png`, `p6b-03-events.png`); the compute-queue submissions (1 in c1, 3 in c2, 48 in b1) are in the Frame summary only (`p6a-01-loaded.png`, `p6b-01-loaded.png`). Both captures have the same 5 waits / 8 signals and 274 graphics command buffers.

## 3. How the numbers were read

RGP 2.7.1 has no CLI/export. Events > Wavefront occupancy has a "Memory (bytes) counters" row (Fetch size, Local video memory bytes, Write size, PCIe bytes). Dragging a time region in the wavefront graph and hovering that row shows a tooltip that is the **aggregate over the region** **[fact]** (`p6a-04-select-all.png`; sums of the bins reproduce the whole-frame value in all three captures, section 2). With an *event* selected the tooltip is instead the single SPM sample under the cursor (PCIe 128 B / 37 KB / 181 KB / 19 KB at four x positions for event 1093, `p6a-16-tooltip-probe-event1093-x{500,1000,1500,1900}.png`), so per-event totals were taken by dragging over each event's exact span. The scan used 10 px bins (241.5 us on c1, 224 us on c2); c1 outside 4.69-30.29 ms used 0.97 ms bins. Event-type presence per bin comes from the Event timeline name filter (substring `vkCmdDispatch`, `vkCmdDrawMeshTasks`, `vkCmdCopy*`, ...) and PSO presence from the same filter with `0x<PSO hash>`, screenshotted at full zoom and reduced to per-pixel-column presence (24 us/px on c1, 22 us/px on c2; `evidence-c1/filter-*.png`, `evidence-c2/filter-*.png`). Per-bin evidence crops (tooltip + selection details) are in `evidence-c1/`, `evidence-c2/`, `base-43011/evidence/`.

## 4. PCIe time profile

Per bin rate distribution **[fact]** (`data-*/..._bins_*.csv`): max 14.78 GB/s (c1), 14.33 GB/s (c2); p90 13.1 / 11.9 GB/s; median 7.9 GB/s (c1, 4.69-30.29 ms scan only) / 3.3 GB/s (c2, whole frame). The link is PCIe 3.0 x16 per your context (15.75 GB/s raw per direction), so the rates are at the link ceiling. The counter is "bytes sent and received", so read vs write cannot be separated here **[inference: at 13-14.8 GB/s one direction dominates, i.e. mostly GPU reads]**.

| bins with PCIe rate | c1 time (ms) | c1 PCIe MB | c1 % of frame | c2 time (ms) | c2 PCIe MB | c2 % of frame |
|---|---|---|---|---|---|---|
| >= 12 GB/s | 5.07 | 67.0 | 33.5% | 3.58 | 46.8 | 25.0% |
| >= 10 GB/s | 8.94 | 109.7 | 54.8% | 8.29 | 99.5 | 53.0% |
| >= 8 GB/s | 12.56 | 143.4 | 71.7% | 12.10 | 134.0 | 71.4% |
| >= 6 GB/s | 15.70 | 165.7 | 82.8% | 15.24 | 156.2 | 83.2% |

(c1 rows cover the 4.69-30.29 ms fine scan; the 0.97 ms scan outside it peaks at 4.75 GB/s.)

### 4.1 c1 episodes (>=8 GB/s, gaps of one bin merged), ranked by bytes

| rank | # | time (ms) | dur (ms) | PCIe MB | % of frame | GB/s | dispatch / mesh-draw / copy presence | what runs |
|---|---|---|---|---|---|---|---|---|
| 1 | E3 | 12.41-17.24 | 4.83 | 51.11 | 25.5% | 10.6 | 2% / 100% / 0% | one CommandList with several `RenderPass` regions, events ~1412-2270, all `vkCmdDrawMeshTasks[Indirect]EXT`; PSOs 0x2367E6209ED8D9DD (56% presence), 0xF875ACB2CCA673AC (46%); selection 12.29-17.39 ms: 52.51 MB, 34,003 waves (56% PrimS / 44% PS), mean wave 67.6 us (`p6a-40-E3-zoom.png`) |
| 2 | E2 | 8.55-11.45 | 2.90 | 30.45 | 15.2% | 10.5 | 94% / 7% / 5% | compute: 1089-1095 (1091 `vkCmdDispatch(227,1,1)` CS 957cbad6f4b92d8b; 1092 `(3358,1,1)` CS d5a60c154f21522e; 1093 `(1789,1,1)` CS 3d04783070c0c52c), 1101 `vkCmdDispatchIndirect(14440,1,1)`, 1112-1118 (dispatches of 19-270 groups, 140-176 us), and 1134-1154: dispatches of 1-552 groups lasting 390-452 us each (1148/1150 both span 10,936.5-11,388.7 us) (`p6a-06-zoom-bin10.png`, `p6a-09-event-timing-view.png`, `p6a-31-most-expensive-desc.png`) |
| 3 | E8 | 27.39-29.80 | 2.42 | 25.76 | 12.9% | 10.7 | 20% / 95% / 0% | mesh draws (+ some `vkCmdDrawIndexedIndirect`), PSO 0xD0BB0393300F754B (41% presence) |
| 4 | E6 | 23.28-24.73 | 1.45 | 17.55 | 8.8% | 12.1 | 7% / 97% / 0% | events 4011-4027, 17 `vkCmdDrawMeshTasksIndirectEXT` under one RenderPass, all start 23.24-23.32 ms and end 24.64-24.65 ms (1.33-1.40 ms each, work duration only 250-470 us), 136 waves in the window; PSOs 0x5DF34576FB078E64, 0x81E9E9821F1C64B4, 0xD89357E1BBDFB3CD, 0x93E084A6C46E1CB6, 0xC8DCBD7B3372B19A (`p6a-10-zoom-bin24.png`, `p6a-31-most-expensive-desc.png`) |
| 5 | E1 | 4.93-5.89 | 0.97 | 10.61 | 5.3% | 11.0 | 45% / 70% / 7% | tiny dispatches first (114 `(1,1,1)` 1 wave 140 us; 121 `(8,1,1)` 8 waves 175 us; 151 `DispatchIndirect(792,1,1)` 53 us) then RenderPass mesh draws from ~5.2 ms; first CopyBuffer/CopyBufferToImage events (IDs 25-106) sit at 4.8-4.97 ms (`p6a-20-E1-zoom.png`) |
| 6 | E5 | 21.11-21.83 | 0.72 | 7.34 | 3.7% | 10.1 | 17% / 93% / 0% | mesh draws, PSOs 0x5DF34576FB078E64 (90%), 0x891AA53F23DDBB6B |
| 7 | E7 | 26.42-26.91 | 0.48 | 5.27 | 2.6% | 10.9 | 100% / 0% / 15% | dispatches |
| 8 | E4 | 20.14-20.38 | 0.24 | 2.35 | 1.2% | 9.7 | 0% / 100% / 0% | mesh draws |
| | all | | **14.01** | **150.4** | **75.2%** | 10.7 | | |

### 4.2 c2 episodes, ranked by bytes

| rank | # | time (ms) | dur (ms) | PCIe MB | % of frame | GB/s | dispatch / mesh-draw / copy presence | what runs |
|---|---|---|---|---|---|---|---|---|
| 1 | E4 | 6.54-11.25 | 4.70 | 47.91 | 25.5% | 10.2 | 3% / 100% / 0% | the same mesh RenderPass: PSOs 0x2367E6209ED8D9DD (51%), 0xF875ACB2CCA673AC (45%), 0x9A1642E6736A2173 (18%); selection 6.51-11.54 ms: 50.15 MB, 37,213 waves, mean wave 59.2 us (`p6b-41-E4-window-aggregate.png`, `p6b-40-E4-meshpass-zoom.png`); examples: 1801/1802 mesh draws 8.18-8.61 ms 3.7-3.8 MB, 1830/1870 3.65 MB each in ~300 us, 2014 `vkCmdDrawMeshTasksEXT` 5.02 MB in 449 us |
| 2 | E9 | 23.35-24.91 | 1.57 | 19.29 | 10.3% | 12.3 | 0% / 100% / 0% | events 6755-6763, 9 mesh draws, 1.52-1.67 ms each, 105-124 waves, PSOs 0xDE8957002167A75A, 0x38EB440F3D5338B4, 0x1A32B23BCD56ABC3, 0x600ED8948B43032E, 0x4160854A2A4BC985 (70-80% presence each) (`p6b-20-E9-stall-zoom.png`) |
| 3 | E8 | 21.33-22.90 | 1.57 | 16.30 | 8.7% | 10.4 | 9% / 96% / 0% | mesh draws, DrawIndexedIndirect 14% |
| 4 | E3 | 3.85-4.97 | 1.12 | 13.12 | 7.0% | 11.7 | 98% / 0% / 0% | 1139/1140 `vkCmdDispatch(227,1,1)`/`(3358,1,1)` 4.02-4.50 ms 6.69 MB, 1141 `(1789,1,1)` 4.31-4.67 ms 4.99 MB (same CS hashes as c1 1091-1093) |
| 5 | E5 | 13.94-15.28 | 1.34 | 12.45 | 6.6% | 9.3 | 8% / 100% / 0% | mesh draws, PSOs 0x5DF34576FB078E64 (93%), 0x891AA53F23DDBB6B (88%) |
| 6 | E1 | 1.17-2.06 | 0.90 | 10.47 | 5.6% | 11.7 | 47% / 70% / 0% | dispatch then mesh |
| 7 | E7 | 19.98-20.88 | 0.90 | 9.47 | 5.0% | 10.6 | 17% / 95% / 0% | mesh draws, PSO 0xD0BB0393300F754B (30%) |
| 8 | E6 | 18.42-18.86 | 0.45 | 4.84 | 2.6% | 10.8 | 100% / 0% / 10% | dispatches |
| 9 | E2 | 2.51-2.96 | 0.45 | 4.21 | 2.2% | 9.4 | 100% / 0% / 10% | dispatches |
| 10 | E10 | 32.76-32.98 | 0.22 | 2.43 | 1.3% | 10.8 | 100% / 0% / 0% | dispatches |
| | all | | **13.22** | **140.5** | **74.8%** | 10.6 | | |

All numbers **[fact]** from the bins CSVs and filter screenshots; the "what runs" column is read from `p6*-31-most-expensive-desc.png`, `p6*-15-pipelines.png`, the event Details panels (`p6a-07-ev1093*.png`, `evidence-c*/ev_ep*`) and the zoom screenshots named above. Pass names in the capture are generic (`CommandList / RenderPass`); the stable identifiers are the PSO / shader hashes, which recur across captures: 0x2367E620.., 0xF875ACB2.., 0x5DF34576.., 0x891AA53F.., 0xD0BB0393.., 0x9A1642E6.., 0x67C018B8.. (CS), and CS 957cbad6f4b92d8b, d5a60c154f21522e, 3d04783070c0c52c (event IDs shift: c1 1091-1093 = c2 1139-1141). The stalled draw group differs in PSOs between c1 and c2 but sits at the same place (23.3 ms) with the same signature.

### 4.3 Top events by duration, and the PCIe inside their span

PCIe bytes are measured over the event's own start-end (drag over the span); concurrent events share the same window, so identical values mean the same burst, not additive bytes.

| capture | event | call | start-end (us) | dur (us) | PCIe in span | GB/s | waves in span |
|---|---|---|---|---|---|---|---|
| c1 | 4023 | `vkCmdDrawMeshTasksIndirectEXT` | 23247.0-24648.2 | 1401.2 | 17,686,048 | 12.8 | 136 |
| c1 | 4011 | same | 23243.1-24643.3 | 1400.2 | 17,708,448 | 12.8 | 136 |
| c1 | 4025 | same | 23319.8-24648.2 | 1328.4 | 16,721,152 | 12.8 | 136 |
| c1 | 9460 | `vkCmdDispatchIndirect(402,1,1)` | 38180.0-38695.1 | 515.1 | **60,608** | 0.1 | 1,037 |
| c1 | 1091 | `vkCmdDispatch(227,1,1)` | 9812.8-10296.9 | 484.0 | 6,608,704 | 13.8 | 6,386 |
| c1 | 1092 | `vkCmdDispatch(3358,1,1)` | 9813.0-10287.3 | 474.3 | 6,501,952 | 13.9 | 5,593 |
| c1 | 9459 | `vkCmdDispatchIndirect(10,1,1)` | 38179.6-38639.3 | 459.7 | **58,560** | 0.1 | 1,037 |
| c1 | 1150 / 1148 | `vkCmdDispatch(4,1,1)` / `(68,1,1)` | 10936.6-11388.7 | 452.1 / 451.7 | 5,706,752 | 12.8 | 1,145 |
| c2 | 6756 / 6755 | `vkCmdDrawMeshTasksIndirectEXT` | 23277.6-24944.3 | 1666.6 / 1663.1 | 20,003,712 / 20,023,680 | 12.3 | 124 |
| c2 | 6762 / 6763 | same | 23362.9-24943.7 | 1580.8 / 1520.1 | 19,100,544 / 18,637,312 | 12.3-12.5 | 105 |
| c2 | 1139 / 1140 | `vkCmdDispatch(227,1,1)` / `(3358,1,1)` | 4017.4-4506.1 | 488.7 / 488.5 | 6,690,464 | 14.0 | 5,749 |
| c2 | 2014 | `vkCmdDrawMeshTasksEXT [mesh]` | 9505.1-9954.0 | 448.9 | 5,015,680 | 11.4 | 3,166 |
| c2 | 1802 / 1801 | `vkCmdDrawMeshTasksIndirectEXT` | 8182.6-8616.3 | 433.7 / 422.5 | 3,828,864 / 3,670,784 | 8.9 | 2,103 |
| c2 | 9377 / 9376 | `vkCmdDispatchIndirect(402,1,1)` / `(10,1,1)` | 34042.3-34434.8 | 392.0 / 323.3 | **13,760** | 0.0 | 1,037 |
| c2 | 1141 | `vkCmdDispatch(1789,1,1)` | 4305.1-4665.5 | 360.4 | 4,987,008 | 14.1 | 4,595 |
| c2 | 1870 / 1830 | `vkCmdDrawMeshTasksIndirectEXT` | 8773.6-9077.7 / 8464.3-8765.5 | 304.2 / 301.2 | 3,649,152 / 3,657,216 | 12.2 | 1,724 / 1,487 |

**[fact]** The longest events by duration (`p6a-31-most-expensive-desc.png`, `p6b-31-most-expensive-desc.png`) are: c1 the 17 stall draws 4011-4027 (1.33-1.40 ms) then dispatches at 0.45-0.52 ms; c2 the 9 stall draws 6755-6763 (1.52-1.67 ms) then dispatches at 0.32-0.49 ms and mesh draws at 0.30-0.45 ms. Duration alone does not mean PCIe: the late 0.32-0.52 ms dispatches (9459/9460, 9376/9377) moved only 14-61 KB.
**[inference]** For the stall draws and the dispatch groups, bytes / duration = 12.3-14.1 GB/s, i.e. each event lasts exactly as long as the PCIe transfer of the bytes in its window; their own shader work is small (Details "Work duration" 250-470 us of 1,400 us; 1-wave `vkCmdDispatch(1,1,1)` events taking 140-446 us). So the duration of these events is link time.

### 4.4 Pipelines

PSO hashes with the biggest share of presence in >=8 GB/s bins **[fact]** (filter by `0x<hash>`; `evidence-c1/filter-pso_*.png`, `evidence-c2/filter-c2pso_*.png`; totals from the Pipelines pane `p6a-15-pipelines.png`, `p6b-15-pipelines.png`):

| PSO | pane total / events (c1; c2) | % of its presence in >=8 GB/s bins (c1; c2) | where |
|---|---|---|---|
| 0x2367E6209ED8D9DD | 2.64 ms / 247; 2.40 ms / 227 | 91%; 89% | big mesh pass (c1 E3, c2 E4) |
| 0xF875ACB2CCA673AC | 2.35 ms / 65; 2.10 ms / 58 | 89%; 87% | big mesh pass |
| 0x5DF34576FB078E64 | 3.89 ms / 221; 2.31 ms / 220 | 55%; 50% | c1 E4-E6, c2 E5 (+ 4026 inside the c1 stall) |
| 0x891AA53F23DDBB6B | 1.10 ms / 53; 1.13 ms / 53 | 44%; 61% | c1 E4/E5, c2 E5 |
| 0xD0BB0393300F754B | 1.04 ms / 193; 0.98 ms / 167 | 91%; 68% | c1 E8, c2 E7/E8 |
| 0x9A1642E6736A2173 | 1.03 ms / 22; 0.93 ms / 22 | 71%; 70% | big mesh pass |
| 0x67C018B830BC0A84 (CS) | 1.14 ms / 140; 1.11 ms / 144 | 18%; 20% | spread everywhere (many tiny dispatches) |
| stall-group PSOs | c1: 0x81E9E9821F1C64B4 (749 us avg/event), 0xD89357E1BBDFB3CD, 0x93E084A6C46E1CB6, 0xC8DCBD7B3372B19A; c2: 0xDE8957002167A75A, 0x38EB440F3D5338B4, 0x1A32B23BCD56ABC3, 0x600ED8948B43032E, 0x4160854A2A4BC985 | 64-93%; 73-79% | E6 / E9 |

Full presence/episode matrices are in the data CSV/JSON files and reproduced by the filter screenshots.

## 5. Event-type attribution

| window class (per bin) | c1 bins | c1 time (ms) | c1 PCIe MB (% frame) | c1 avg GB/s | c2 bins | c2 time (ms) | c2 PCIe MB (% frame) | c2 avg GB/s |
|---|---|---|---|---|---|---|---|---|
| mesh-draw only (draw >=80%, dispatch <=20%) | 54 | 13.04 | 114.5 (57.2%) | 8.78 | 65 | 14.56 | 126.0 (67.1%) | 8.65 |
| dispatch only | 19 | 4.59 | 37.8 (18.9%) | 8.24 | 53 | 11.87 | 30.5 (16.2%) | 2.57 |
| both >=50% | 5 | 1.21 | 8.7 (4.3%) | 7.19 | 6 | 1.34 | 8.8 (4.7%) | 6.54 |
| other / mixed | 28 | 6.76 | 25.8 (12.9%) | 3.82 | 56 | 12.55 | 22.4 (11.9%) | 1.79 |
| outside the fine scan (c1 30.29-42.97 ms) | - | 12.7 | 13.3 (6.6%) | 1.0 | - | - | - | - |

**[fact]** (`data-c1/c1_fine_bins_241us.csv`, `data-c2/c2_fine_bins_224us.csv`, cov_* columns = fraction of the bin during which at least one event of that type is on the Event timeline). The c1 tail (30.3-42.97 ms) has dense `vkCmdCopyImage` runs and only 13.0 MB at ~1 GB/s; 9.5 MB of it sits in 11 of 13 bins that also contain copy events, so copy vs draw cannot be separated there (it is 6.6% of the frame).

### Copies (`vkCmdCopy*`)

- **[fact]** Copy events are tiny on the timeline: 0.6-7 us each, grouped as `CommandList > CopyBatch > vkCmdCopyBuffer / vkCmdCopyBufferToImage / vkCmdCopyImage / vkCmdCopyImageToBuffer` (`p6a-12-evtiming-copy-view.png`, `p6a-13b-evtiming-copy-top.png`). c1/c2 each have 471 `vkCmdCopyImage`; b1 had 1,747 `vkCmdCopyBufferToImage` plus 48 compute submissions that the new captures lack (1 / 3).
- **[fact]** The dense `vkCmdCopyImage` runs at ~30-34 ms (c1) coincide with 0.01-0.09 MB per 0.97 ms bin; copy-only bins carry 0.154 MB (c1, 1 bin) and 0.138 MB (c2, 2 bins). Copy presence inside the saturated episodes is 0-15%: none in E3, E4, E5, E6, E8 (c1) and E1, E3, E4, E5, E7, E8, E9, E10 (c2); 5-15% in c1 E1, E2, E7 and 10% in c2 E2, E6 (`data-*/..._episodes_ge8GBps.json`).
- **[inference]** Copies are not the PCIe source: at most 8.6% / 8.3% of bytes share a bin with a copy event (upper bound, with overlapping draws/dispatches) and the rate is lower there. A CP/DMA copy shows as a ~1 us CP marker without waves, so its bytes cannot be excluded individually, but the big saturated windows (E3/E4, E6/E9, E8) contain no copy event at all.
- **[inference]** b1 (old frame) is different in kind: 26 of 46 bins contain copy events and hold 65% of the bytes at 3.65 GB/s average (1.39 ms bins, mixed windows), 16 bins contain `vkCmdCopyBufferToImage` (81.1 MB, 41.7%), so uploads probably contributed to the older baseline's PCIe. At 1.39 ms resolution b1's bytes split mesh-draw-only 23.8% / dispatch-only 22.8% / both 8.2% / mixed 45.3% (`base-43011/bins_with_coverage.csv`, `base-43011/evidence-filters/`); the new captures' ~190-200 MB per frame is almost entirely shader traffic.

## 6. Card time cost

| | c1 | c2 |
|---|---|---|
| SQTT timeline | 42.97 ms | 40.42 ms |
| non-empty time (timeline minus zero-wave bins) | 37.9 ms | 35.5 ms |
| time in bins >= 6 GB/s | 15.70 ms (41% of non-empty) | 15.24 ms (43%) |
| time in episodes >= 8 GB/s (merged) | 14.01 ms | 13.22 ms |
| link-busy time: bytes / 13.2 GB/s (mean of >=12 GB/s bins) | 15.2 ms | 14.2 ms |
| episode time vs bytes / 12.5 GB/s | E3 4.83 vs 4.09 ms; E2 2.90 vs 2.44; E6 1.45 vs 1.40; E8 2.42 vs 2.06 | E4 4.70 vs 3.83; E9 1.57 vs 1.54 |

Throughput by regime **[fact]** (waves counted in each bin include long waves overlapping bin edges, so waves/us is an upper bound in stall bins):

| window set | time (ms) | PCIe GB/s | waves/us | wave-weighted mean wave (us) | VRAM fetch GB/s |
|---|---|---|---|---|---|
| c1 bins >= 8 GB/s | 12.56 | 11.42 | 14.4 | 53.5 | 84 |
| c1 PCIe-free tail (>= 30.96 ms) | 11.88 | 1.09 | 117.6 | 4.6 | 389 |
| c2 bins >= 8 GB/s | 12.10 | 11.08 | 16.5 | 44.9 | 83 |
| c2 PCIe-free tail (>= 24.9 ms, non-empty) | 12.55 | 1.14 | 127.1 | 5.1 | 406 |
| b1 bins >= 8 GB/s (1.39 ms bins) | 6.96 | 9.54 | 10.9 | 61.4 | 71 |
| b1 tail (>= 46 ms) | 16.74 | 2.31 | 105.9 | 5.9 | 305 |

Wave occupancy read off the graph is ~18-20% in saturated windows and ~20% in the PCIe-free active windows of c2 (pixel estimate **[inference]**), so it is not the occupancy that drops but the wave turnover: slots are held by stalled waves.
**[inference]** Cost: the saturated windows are ~14-15.7 ms per frame (~40% of the non-empty GPU time); episode durations are within 1.0-1.25x of bytes/12.5 GB/s, i.e. they are essentially pure transfer time. That is the upper bound of what moving the data to VRAM can recover (if the freed time then runs at tail speed, most of it); the 1.8 ms you measured means only a small part of these bytes moved. c1's derived busy time is 2.8 ms below b1's (35.58 vs 38.37 ms; your notes say 1.8 ms) while PCIe bytes are 3% higher (194.35 -> 200.08 MB), i.e. the small gain did not come with a PCIe reduction.

## 7. Conclusion

- **[fact]** The remaining ~190-200 MB per frame come from the *first* 25-30 ms of the GPU timeline, in ~8-10 link-saturating bursts: one mesh-shader RenderPass (25.5% of bytes, 4.7-4.8 ms), compute dispatch groups (5-30 MB per group), ~1.5 ms mesh-draw stalls pulling 17-20 MB through 105-136 waves, and further mesh passes. The same PSOs/shaders recur in both captures, so it is structural, not a one-off.
- **[inference]** They are GPU shader reads of resources that still live in system memory (mesh/task shaders and compute kernels), not copies or the profiling data: copies are <=9% upper bound and low-rate; the profiling overhead (217-219 MB, 5.2-5.5 GB/s) is reported by RGP as written to video memory, and SQTT data should scale with waves/instructions (peak in the wave-dense PCIe-free tail, small during the 105-136-wave stalls), the opposite of the PCIe profile.
- **[inference]** The GPU-side PCIe counter shows no drop after your pool move, so either the moved pool contributed only a small part of the PCIe bytes (its 263 MB/frame in your counters may be mostly cache hits that never reached PCIe), or other pools replaced it. Next steps that would settle it: log the memory heap/type of every buffer bound by the PSOs/CS hashes above (not by event ID, IDs shift between frames), then place the mesh-pass (0x2367E620.., 0xF875ACB2.., 0x9A1642E6..) and compute-group buffers (CS 957cbad6.., d5a60c15.., 3d047830..) in VRAM and re-capture: E3/E4 (51/48 MB, ~4.8 ms) and the stall (17-20 MB, ~1.5 ms) should vanish from the PCIe profile first.

## 8. Limits

- SPM sample period was not measured; bins of 224-241 us hold many samples. Bytes in a window are attributed by time overlap; concurrent events share windows, so per-event numbers are window totals, not per-event bytes.
- Whole-frame mean wave / fetch move ~1% with the drag extent (section 2).
- OCR slips seen and fixed: one dropped leading digit (b1 bin 18: 11,173,792 B, verified on `base-43011/evidence/bin018.png`; the script now OCRs each tooltip twice and keeps the longer digit string, its re-run gave bins/whole = 1.0014); a ',' vs '.' misparse in c1 fine bin 4 (2,927,872 B). All bin sums were checked against whole-frame values; Frame summary OCR text can still misread single digits (e.g. "271" for 471) so the table above was read from the screenshots.
- The Frame summary frame duration of c2 (71.85 ms) is longer than its SQTT timeline (40.42 ms); I could not establish from RGP how it is computed.
- Not checked: PCIe read vs write split; which buffers/heaps the shaders read; Instruction timing was only opened for c1 event 1092 (CS d5a60c154f21522e: VALU 1.4%, VMEM 0.2%, SMEM 0.3% utilization, `s_waitcnt lgkmcnt(0)` stalls of 1,057-3,048 clk after scalar buffer loads; `p6a-50-it-1092.png`), which shows a memory-latency-bound kernel but cannot say VRAM vs system memory.
- Only one old capture (43011) was re-read; 43677/44467 figures are from the notes. 43011 is a streaming-heavy frame (1,747 `vkCmdCopyBufferToImage`, 48 compute submissions) and c1/c2 are not, so the 194 -> 200/188 MB comparison is between different frame types **[inference]**: a PCIe reduction from the pool move could be hidden by the loss of upload traffic or by frame-to-frame variation (notes: 194 / 230 / 469 MB across three old frames).

## 9. Files

- Script: `rgp-view.sh (a local helper, not in the repository)` (`all|open|attach|summary|counters|bins|shot|close`; the UI map with click/key targets for every pane is in its header; Xvfb :77, DISPLAY passed per command only). Usage: `rgp-view.sh all <capture.rgp> <outdir> 40` = open + Frame summary shots/OCR + whole-frame counters + 40 px time bins (~5-6 min for the 0.4-0.5 GB captures, load ~20-40 s; the 1.2 GB old captures need >5 min to load and ~10 GB RSS). Validation: c1 `all` (open kills the previous RGP and relaunches; `script-test-c1/`: counters PCIe 200,083,680 B, 46 bins sum 200,085,952 B, ratio 1.0000, same Frame summary text as my manual read); b1 `attach` + `summary` + `counters` + `bins` (`base-43011/`: PCIe 194,353,792 B, bins/whole 1.0014); final smoke test of the patched OCR merge on c1 (`counters` + `bins 400`, ratio 1.0000). `rgp-view.sh close` kills the RGP/Xvfb it manages (only processes whose environ has DISPLAY=:77).
- Figure: `p6-pcie-timeline-both.png`. Data: `data-c1/`, `data-c2/` (bins CSV, episodes JSON, top events JSON), `base-43011/bins.csv`, `base-43011/bins_with_coverage.csv`, `base-43011/counters.json`.
- Key screenshots: c1 `p6a-01-loaded.png`, `p6a-01b-summary-crop.png`, `p6a-02-summary-scrolled.png`, `p6a-04-select-all.png`, `p6a-06-zoom-bin10.png`, `p6a-10-zoom-bin24.png`, `p6a-11-filter-copy.png`, `p6a-15-pipelines.png`, `p6a-20-E1-zoom.png`, `p6a-31-most-expensive-desc.png`, `p6a-40-E3-zoom.png`, `p6a-50-it-1092.png`, `p6a-60-system-info.png`; c2 `p6b-01-loaded.png`, `p6b-02b-summary-crop.png`, `p6b-04-select-all.png`, `p6b-15-pipelines.png`, `p6b-20-E9-stall-zoom.png`, `p6b-31-most-expensive-desc.png`, `p6b-40-E4-meshpass-zoom.png`, `p6b-41-E4-window-aggregate.png`; baseline `base-43011/01-frame-summary-top.png`, `base-43011/02-frame-summary-scrolled.png`, `base-43011/10-counters-whole-frame.png`.

## Review

Checked after the analysis, against its own data and the driver's source.

- **Arithmetic.** [fact] Recomputed from the bin CSVs (`data-c1/c1_fine_bins_241us.csv`, `data-c2/c2_fine_bins_224us.csv`): every figure of the threshold table (section 4), the window-class table (section 5) and the copy bound (8.6 % / 8.3 %) reproduces exactly; the rate column equals bytes over duration in every bin; maxima 14.78 / 14.33 GB/s. The c1 fine scan (4.69-30.29 ms) holds 186.8 of the frame's 200.08 MB; the 13.3 MB outside it matches the 6.6 % the report gives for the tail.
- **Profiling traffic is not in the PCIe figure.** [fact] RADV places both trace buffers in VRAM: the thread-trace buffer (`radv_sqtt_init_bo` in `src/amd/vulkan/tools/radv_sqtt.c`: "it must be in VRAM") and the counter-sample buffer (`radv_spm_init_bo` in `radv_spm.c`); the copy to a GTT staging buffer is made after the captured frame. The 217-219 MB of profiling data therefore does not cross PCIe during the frame, which the report had left as an inference.
- **"Did not go down" is weaker than the headline.** [inference] The only re-read baseline (frame 43011) is a streaming-heavy frame (1,747 buffer-to-image uploads, 48 compute submissions); the new frames are not. The solid statement is that 190-200 MB a frame remain with the pool on the card; whether the move reduced PCIe traffic at all is not established by these captures. The runtime's own counter that fell from ~268 to ~5 MB a frame (`VICTORY_CARD_RAM_READS`) counts bytes of buffers bound in place in RAM, not bytes the card actually read over the bus.
- **Direction.** The counter adds bytes sent and received; reads and writes cannot be separated. Shader stores into title memory that lives in RAM would count too. In c1's bins at 8 GB/s or more the write counter (VRAM and PCIe together) totals 96.5 MB against 143.4 MB of PCIe bytes, so writes cannot be ruled out as part of the traffic.
- **The 14-16 ms is a ceiling.** Work overlaps the transfers; what moving the data to VRAM recovers depends on what the waves do once they stop waiting. The 1.8 ms measured for the pool move is a lower anchor, not a prediction.
- **Which memory is read is not identified.** [hypothesis, since tested] The leading candidate was the cacheable 3977 MB pool of physical pages. A card-only copy of it changed nothing, nor did one of the title's 1162 MB of committed memory ([unified-memory.md](unified-memory.md#pools-of-physical-pages)), nor did moving the runtime's shared buffers to VRAM ([gpu-memory-rmv.md](gpu-memory-rmv.md#review)). Still open.
