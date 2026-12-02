# Driving frames in RGP (2026-11-30)

Four RGP captures taken while driving fast in the open world on the reference box, same build and settings as [pcie-traffic-rgp.md](pcie-traffic-rgp.md); capture and analysis method in [profiling.md](profiling.md).
The analysis below is the analyst's report as written; machine paths are replaced by placeholders (`<captures>/`, `<exports>/`, `<shots>/`, `<tools>/`).

## RGP drive2 report: PCIe, memory counters and card gaps in the four driving captures (frames 28243, 28531, 29003, 29553) vs the standing ones (26351, 27727)

Captures: `<captures>/..._15.45.23_frame28243.rgp` (**D1**, viewer "Frame 28242"), `..._15.45.54_frame28531.rgp` (**D2**, "Frame 28530"), `..._15.46.26_frame29003.rgp` (**D3**), `..._15.46.59_frame29553.rgp` (**D4**); standing `<captures>/..._09.38.19_frame26351.rgp` (**c1**) and `..._09.39.10_frame27727.rgp` (**c2**, numbers from `pcie-traffic-rgp.md`). All: NAVI21, RGP 2.7.1, 4 SQTT streams + SPM, trace mode, profile_peak. "The title" = the Xbox Series dump.
Tags: **[fact]** = read from a file, source line, screenshot or CSV named next to it, or measured by a script I ran; **[inference]** = my interpretation; **[hypothesis]** = plausible, not tested; **[to be verified]** = needs data I cannot get here. MB = 10^6 bytes.

### 0. Answers in short

1. **PCIe per frame (Q1).** **[fact]** Driving frames carry *less or equal* PCIe than standing: RGP whole-frame reading **167.6 MB (D1), 181.8 (D2), 149.6 (D3), 168.2 (D4)** vs 200.1 / 187.7 (c1 / c2); that is -6% to -23%. The link-rate bursts are still there: max 240 us bin 13.7-14.3 GB/s; bins at >=8 GB/s last **8.88 / 11.76 / 8.40 / 10.56 ms** (standing 12.72 / 11.76) and hold **60 / 68 / 62 / 68%** of the frame's PCIe bytes (standing 72 / 70%); relative to card-busy time that is 25-32% (standing 35-36%). **[fact + inference]** The bursts sit in the same passes as standing: the submission with most PCIe in every capture is the 25-27-command-buffer "main scene" submission, whose big mesh `RenderPass` (PSOs 0x2367E620.., 0xF875ACB2.., 0x9A1642E6..) holds the largest single burst (29-33 MB in D1/D3/D4, 47.7 MB in D2, vs 51-56 MB standing); the other bursts are the same mesh-draw groups (PSOs 0x5DF34576.., 0x891AA53F.., 0xD0BB0393..) and dispatch groups. Copies are not a new burst source: columns holding `vkCmdCopyBufferToImage` carry at most 5.1% of the frame's PCIe bytes (an upper bound).
2. **Other counters (Q2).** **[fact]** vs the standing mean (RGP whole-frame readings): fetch **-9.2 / -2.8 / -0.7 / -4.0%** (D1/D2/D3/D4), local video memory **-13.7 / -8.2 / +0.8 / -8.9%**, write **-14.1 / -6.9 / -4.4 / -9.1%**. None is higher except local video memory in D3 (+0.8%).
3. **D1 gaps with work queued (Q3).** **[fact]** D1 idles 47.90 ms in 78 gaps (RGP: GPU idle 57.67%; its Frame summary calls the frame "CPU bound", as it does for c1); the card really is idle in them (SPM GPU-busy 2.1%). Cutting each gap at two CPU stamps of the submission that ends it: **16.1 ms** lie before its first command-buffer stamp, **17.1 ms** between that stamp and the return of its `vkQueueSubmit2` call (the RGP wrapper's per-command-buffer loop plus the real call; sub #42: Enqueue 5,106 us, GPU start 0.01 ms after the call returned), and **14.7 ms after the call had returned**, the only part that is really "work handed in, card not started". The earlier "queued" figure (31.8 ms) and RGP's *Enqueue duration* are the last two parts together. What the card waits for in those 14.7 ms is **not visible in RGP**: wait/signal records carry CPU stamps only, and the semaphore graph has nothing external to wait for (graphics waits are on the graphics queue's own timeline semaphore, i.e. in-order; compute waits on compute's own; no graphics-compute dependency exists in D1; the only outside wait is on the last 0.01-ms submission, gap 0.01 ms); barriers are 0.16% of the frame. Nearly all of the 14.7 ms (14.60) is in front of submissions that carry some wait, which all but 9 of the 79 do, so this is a weak lead. Largest gaps and the submissions behind them: 4.4; candidate causes (kernel-side dependencies, scheduler delay): 4.5, to be tested with a kernel trace.
4. **What driving adds (Q4).** **[fact]** Not PCIe, not card time: **1,147-2,187 `vkCmdCopyBufferToImage` per frame** (c1: 38 counted, c2 <=369), **+45 submissions in D1 (79 vs 34) and +23 in D3 (57)**, 17 / 11 compute-family submissions (standing 1-3) whose command buffers total 0.2 / 0.3 ms of card time, 79 waits / 159 signals in D1 (standing 35 / 74-76), 17-18 sync primitives (standing 13). D4 has standing's structure (34 submissions) but 2,187 copies. No DMA/transfer queue exists in any capture, and RADV's RGP queue timing would not record one.
5. **Drive #2 (Q5).** **[fact]** RGP **refuses the file** ("The profile ... could not be loaded", `<shots>/D2-orig-01-after45s.png`). Cause **[fact from the file + Mesa source]**: the code-object *loader events* chunk and the *PSO correlation* chunk each hold **one more record** than their headers say (+40 B and +88 B), so every later chunk is out of place; all data after them (queue events, 4 SQTT streams, SPM) is intact. A copy with those two counts raised by one **opens in RGP** (`<shots>/D2fix-01-summary.png`). D2 is a **hitch frame** (RGP frame 178.6 ms, GPU idle 79.25%) whose card work is normal (36.3 ms busy, 192.6 MB PCIe): the title handed in no command buffers for ~120 ms (second submission stamped at -2.7 ms, next at 117.3 ms; in between only a few wait / signal-only calls, the last two at 21.7 and 55.6 ms).

### 1. Method and how it was validated

**[fact] Direct decode of the capture file.** RGP 2.7.1 has no export, but the file is Mesa's layout (`mesa/src/amd/common/ac_rgp.c`). `rgpfile.py` (new, `<tools>/` (local helpers, not in the repository)) memory-maps a capture read-only and decodes the chunk chain, ASIC clocks, queue table and events, the clock-calibration pair and the **DERIVED_SPM_DB chunk, which holds the counters RGP plots** (Fetch size, Write size, Local video memory bytes, PCIe bytes as one double per 4096-sclk sample, ~1.6 us; formulas in `ac_spm.c` 1790-1845; timestamps are on the same 100 MHz GPU clock as the queue events). `rgpdrive.py` (bins, episodes, per-command-buffer bytes, gaps), `rgpevents.py`, `rgpplot.py`, `rgpfix.py` build on it. **[inference]** RGP's t=0 is the SQTT start: 1.5 us before the first graphics command buffer in c1 / c2 (fitted to p6's GUI bins) and D1 / D2 (checked against GUI tooltips), 56.5 us in D3 and 6.5 us in D4 (fitted to GUI tooltips).

**[fact] GUI under my own Xvfb.** `rgp-view.sh` (rebuilt; Xvfb :78-:83, only PIDs it started), `rgp-gui-pass.sh`, `rgp-gui-pso.sh`, `rgp-probe.py` drive RGP on **copies** (`<captures>/work/`, deleted at the end; sha256 of the six originals identical before and after: `<exports>/sha256-originals-{before,after}.txt`). Whole-frame counters = drag over the whole Wavefront-occupancy graph and hover the Memory (bytes) row, as in p6.

**Validation that the file decode equals what RGP shows [fact]:**

| check | result |
|---|---|
| c1 whole-frame tooltip, re-read today | 200,083,680 / 7,405,156,928 / 2,104,253,216 / 622,631,488 = p6's numbers byte for byte (`<shots>/t02-selall-c1.png`) |
| p6 fine bins of c1 vs the SPM decode | median per-bin error 0.0000, p90 0.0004 (106 bins) |
| RGP Frame summary vs decode | submissions, command buffers, sync primitives, idle % equal for all captures (e.g. D1 79 / 340 / 17 / 57.67%) |
| narrow windows, GUI tooltip vs SPM sum | PCIe within +-0.3% in 10 of 11 windows (D1 36,800,640 vs 36,800,928; D4 -0.17%, +0.24%; D3 +0.22 / +0.07 / -0.27% after the 56.5 us offset; D2fix +0.00 / -0.08 / +0.19 / +0.12%; the other D2fix window +0.75%); fetch and write within ~1%; local video memory in RGP's aggregate is 0-13% below the raw sum (`<shots>/*-probe-*`) |
| RGP "Enqueue duration" vs my first-stamp-to-GPU-start lag | D1 sub #42: 5,106.410 us vs 5.11 ms; D1 sub #4: 5,374.800 us vs 5.37 ms (`<shots>/D1-07-*`, `D1-08-compute-*`) |

**Two definitions to keep in mind.**
- *Frame* = first graphics command buffer start to the end of the last one (RGP's profile length: 42.97 / 40.42 / 83.09 / 174.88 / 43.88 / 35.81 ms). RGP's "Frame duration" counts from the first CPU submit stamp and is longer (43.4 / 71.9 / 83.4 / 178.6 / 65.8 / 65.2 ms); RGP's "GPU idle" uses the GPU span and equals my idle numbers.
- **RGP's aggregates leave out SPM samples outside the time range that has gfx wave data.** **[fact for D2]**: tooltip at 66.0-67.0 ms reads 0 while the file holds 7.88 MB PCIe there (`<shots>/D2fix-probe-66-67ms.png`), and summing the SPM only from ~120 ms on reproduces RGP's D2 whole-frame numbers within 0.1-0.2%. **[inference]** the same rule explains the small whole-frame differences in the other captures (c1's p6 coarse bins also lose samples before the first waves). So RGP's whole-frame totals can be lower than raw SPM sums; I give both. For D1/D3/D4/c1/c2 the difference is 0.1-0.6% for PCIe, 1.3-4.2% fetch; for D2 it is 5.6% PCIe (8.2 MB of PCIe fall in D2's idle gaps).

### 2. Q1 - PCIe bytes per frame, link-limit share, which passes

#### 2.1 Per-frame bytes and time at the link rate (240 us bins from t=0; p6 used 224-241 us)

| capture | RGP whole-frame PCIe (MB) | raw SPM sum (MB) | max bin (GB/s) | time >=8 GB/s | share of frame / of card-busy | bytes in those bins |
|---|---|---|---|---|---|---|
| c1 standing | 200.08 | 200.78 | 14.1 | 12.72 ms | 29.6% / 36.1% | 144.8 MB (72.1%) |
| c2 standing | 187.74 (p6) | 188.79 | 14.2 | 11.76 ms | 29.1% / 34.7% | 132.0 MB (69.9%) |
| **D1** | **167.57** | 168.12 | 13.7 | **8.88 ms** | 10.7% / 25.2% | 101.0 MB (60.1%) |
| **D2** (repaired copy) | **181.80** | 192.61 | 14.3 | **11.76 ms** | 6.7% / 32.4% | 131.8 MB (68.4%) |
| **D3** | **149.57** | 150.48 | 13.9 | **8.40 ms** | 19.1% / 24.6% | 92.5 MB (61.5%) |
| **D4** | **168.22** | 168.38 | 14.2 | **10.56 ms** | 29.5% / 31.3% | 114.6 MB (68.0%) |

Same method on c1 / c2 gives 12.72 / 11.76 ms and 72.1 / 69.9%, against p6's 12.56 / 12.10 ms and 71.7 / 71.4% (partly different bin phase), so the method carries over **[fact]**. The share of the frame is not comparable for D1 / D2 (83 / 175 ms frames with 48 / 139 ms idle); "of card-busy time" is.

| capture | >=6 GB/s (ms / MB / %) | >=8 | >=10 | >=12 |
|---|---|---|---|---|
| c1 | 15.12 / 161.8 / 81% | 12.72 / 144.8 / 72% | 9.36 / 114.2 / 57% | 5.76 / 75.1 / 37% |
| c2 | 14.64 / 152.9 / 81% | 11.76 / 132.0 / 70% | 8.16 / 99.6 / 53% | 4.32 / 56.5 / 30% |
| D1 | 12.72 / 128.1 / 76% | 8.88 / 101.0 / 60% | 6.72 / 81.7 / 49% | 4.32 / 55.1 / 33% |
| D2 | 14.88 / 153.3 / 80% | 11.76 / 131.8 / 68% | 7.92 / 96.8 / 50% | 4.80 / 62.4 / 32% |
| D3 | 11.76 / 115.7 / 77% | 8.40 / 92.5 / 61% | 6.00 / 71.5 / 47% | 3.12 / 40.1 / 27% |
| D4 | 12.72 / 130.0 / 77% | 10.56 / 114.6 / 68% | 6.72 / 81.0 / 48% | 3.60 / 47.0 / 28% |

Timeline of every capture (red = bins >= 8 GB/s, grey = card running a command buffer): `<shots>/drive2-pcie-timeline.png`. Bin CSVs: `<exports>/spm_bins_240us_<cap>.csv`.

**[inference]** Driving does not push more bytes over the link and does not change its character (same ~14 GB/s ceiling, ~30% of the card-busy time at >=8 GB/s). What differs is that the largest burst is smaller (next table).

#### 2.2 Where the bursts fall

Largest PCIe submission and command buffer per capture (graphics queue; `<exports>/cmdbufs_<cap>.csv`):

| capture | main scene submission (N cmdbufs, span, PCIe, % of frame) | top command buffer (gfx ordinal: MB / ms / GB/s) | 2nd, 3rd |
|---|---|---|---|
| c1 | #11 (27, 13.3 ms, 124.2 MB, 62%) | #62: 56.4 / 5.75 / 9.8 | #79: 19.5 / 2.19; #80: 17.8 / 1.39 (12.8 GB/s, p6's 1.4 ms stall draws) |
| c2 | #11 (27, 10.6 ms, 81.5 MB, 43%) | #62: 51.0 / 5.24 / 9.7 | #129: 21.5; #75: 15.4 |
| D1 | #42 (25, 8.1 ms, 55.8 MB, 33%) | #78: 32.6 / 3.31 / 9.8 | #164: 18.2 / 1.55 / 11.7; #91: 12.4 |
| D2 | #11 (27, 11.3 ms, 88.9 MB, 46%) | #67: 47.7 / 4.62 / 10.3 | #80: 23.4; #12: 15.0 |
| D3 | #16 (27, 7.0 ms, 45.6 MB, 30%) | #71: 29.2 / 3.33 / 8.8 | #118: 13.6; #143: 12.1 |
| D4 | #11 (27, 8.9 ms, 67.5 MB, 40%) | #63: 30.7 / 3.07 / 10.0 | #76: 18.7; #12: 14.8 |

**[fact]** Every frame has the same 9-10 large graphics submissions; the one with most PCIe is the 25-27-command-buffer one (2nd large submission in c1 / c2 / D1 / D3, 3rd in D2 / D4), and inside it one command buffer holds 45-64% of that submission's bytes at ~10 GB/s. **[fact]** In driving frames that command buffer is smaller (29-33 MB; D2 47.7 MB; standing 51-56 MB). Other submissions carry more in some driving frames (D1 #62 32.7 MB, D4 #5 21.0 MB, D2 #5 19.3 MB; c2 #20 21.5 MB), so totals move less than the top burst.

Episode-level identification with RGP's event-name filter (PSO hash or call name; screenshot of the filtered timeline per capture, `<shots>/<cap>-05-filter-*.png`; presence per pixel column, upper bound; `<exports>/events-presence-all.txt`):

| capture | big-pass episode (>=8 GB/s) | presence in it | other large episodes |
|---|---|---|---|
| D1 | 43.92-46.08 ms, 25.7 MB (15.3%) | mesh draws 74%, PSO 0x2367E620 64%, 0xF875ACB2 49%, 0x9A1642E6 15%; zoom: 61.6% PrimS / 38.4% PS waves, mean wave 88 us (`<shots>/D1-08-bigpass-zoom.png`) | 56.64-60.24 ms 36.8 MB (mesh 65%, dispatch 41%, PSO 0xD0BB0393 22%); 23.28-24.24 ms 11.2 MB (mesh 52%, dispatch 33%, copy 5%); 47.76-48.96 ms 9.7 MB (PSO 0x5DF34576 96%, 0x891AA53F 78%) |
| D2 | 144.24-148.56 ms, 47.1 MB (24.4%) | mesh 60%, 0x2367E620 42%, 0xF875ACB2 29%, 0x9A1642E6 24% | 158.40-160.56 ms 23.6 MB (dispatch 78%); 150.72-152.64 ms 18.8 MB (0x5DF34576 / 0x891AA53F 100%); 66.24-66.72 ms 6.0 MB: **no event at all** |
| D3 | 8.16-12.00 ms, 33.6 MB (22.3%) | mesh 79%; PSOs 0x2367E620 12%, 0xF875ACB2 8%, 0x9A1642E6 9%, 0x5DF34576 20% | 19.68-22.32 ms 28.5 MB (mesh 81%, PSO 0xD0BB0393 39%); 17.52-18.48 ms 12.1 MB and 6.72-7.68 ms 9.1 MB (dispatches only) |
| D4 | 7.20-9.84 ms, 27.8 MB (16.5%) | mesh 85%, 0x2367E620 35%, 0xF875ACB2 32%, 0x9A1642E6 22%; zoom `<shots>/D4-08-bigpass-zoom.png` | 17.76-21.12 ms 35.1 MB (mesh 69%, dispatch 34%); 2.16-3.84 ms 18.4 MB; 12.00-13.68 ms 16.7 MB (0x5DF34576 95%) |

- **[fact]** The p6 passes recur in all four driving frames: the big mesh pass (0x2367E620.. / 0xF875ACB2.. / 0x9A1642E6..), the PSO 0x5DF34576.. / 0x891AA53F.. mesh draws and 0xD0BB0393.. draws sit under the bursts.
- **[inference]** "Same pass as standing": same PSOs, same position in the frame (large submission #2 / #3, command buffer ~62-78 of 274-323), same ~10 GB/s rate, same wave signature (long mesh/pixel waves in the zoom).
- **[fact]** The compute dispatch group of c1 E2 is identified in p6 by dispatch sizes (227 / 3358 / 1789 groups); those names are absent in D1 / D2 / D3 and present in D4 with 0.0 MB, but dispatch sizes follow content, so this does not show the group is gone **[inference]**. Dispatch-only episodes still exist while driving (D3 12.1 + 9.1 + 7.0 MB, D4 11.2 MB).
- **[fact]** Event types under the bytes (upper bound, share of the frame's PCIe in columns that hold the event; columns are 20-97 us wide):

| capture | mesh draws | dispatches | indexed draws | CopyBufferToImage | CopyImage |
|---|---|---|---|---|---|
| c1 | 68.2% | 25.5% | 4.1% | 0.5% | 0.6% |
| D1 | 61.7% | 37.9% | 1.5% | 2.5% | 1.0% |
| D2 | 49.6% | 42.2% | 7.7% | 5.1% | 3.6% |
| D3 | 55.5% | 32.4% | 3.8% | 4.1% | 2.3% |
| D4 | 66.4% | 22.4% | 4.5% | 3.9% | 0.5% |

  The uploads in D1 (2.5%, <=4.2 MB) and D4 (3.9%, <=6.5 MB) are a small bound; **[inference]** the bytes are still shader reads of system memory by mesh/task shaders and compute kernels, as p6 found.
- **[fact]** One PCIe burst has no traced work: D2 at 66.08-66.80 ms, 7.88 MB (0.72 ms, GPU busy in 215 of 217 samples), inside the idle period; RGP shows 0 there (see section 1). Three more short GPU-busy episodes in D2's idle (~1.1 ms: 61.5 MB fetch; ~7.8 ms: 79 MB; ~108 ms: 78 MB; PCIe 0.15 MB or less) have no captured command buffer either; their source is unknown **[to be verified]**. In every capture the PCIe inside the card's idle gaps is small (0.18-0.79 MB; D2 8.22 MB).

### 3. Q2 - the other memory counters per frame

RGP whole-frame reading (raw SPM sum in brackets; local video memory = Infinity Cache or local video memory bytes):

| capture | Fetch size (GB) | Local video memory (GB) | Write size (GB) | PCIe (MB) |
|---|---|---|---|---|
| c1 | 7.405 [7.669] | 2.104 [2.207] | 0.623 [0.641] | 200.1 [200.8] |
| c2 (p6) | 7.391 [7.609] | 2.124 [2.223] | 0.619 [0.636] | 187.7 [188.8] |
| D1 | 6.717 [6.921] | 1.823 [1.958] | 0.533 [0.547] | 167.6 [168.1] |
| D2 | 7.190 [7.670] | 1.941 [2.410] | 0.578 [0.637] | 181.8 [192.6] |
| D3 | 7.343 [7.556] | 2.132 [2.241] | 0.593 [0.610] | 149.6 [150.5] |
| D4 | 7.102 [7.197] | 1.927 [2.005] | 0.564 [0.576] | 168.2 [168.4] |
| D1 / D2 / D3 / D4 vs mean(c1, c2) | fetch -9.2 / -2.8 / -0.7 / -4.0% | -13.7 / -8.2 / +0.8 / -8.9% | -14.1 / -6.9 / -4.4 / -9.1% | -13.6 / -6.2 / -22.9 / -13.3% |

Sources **[fact]**: `<shots>/<cap>-06b-selall-crop.png` and `-06c-selection-panel.png` (selection 99.61% of each profile), `<exports>/gui-whole-frame-readings.csv`; c1 re-read today equals p6. Profiling overhead reported by RGP is the same 219-229 MB in every capture (1.31-6.41 GB/s of video memory depending on frame length).
**[inference]** Fetch and write follow the amount of shader work in the frame; nothing in the counters points to driving moving more data through VRAM or the link.

### 4. Q3 - drive #1: what the card does in its gaps

#### 4.1 What is idle and since when

**[fact]** D1: frame 83.09 ms, card busy 35.18 ms, idle **47.90 ms in 78 gaps** (= RGP's 57.67%; RGP's Frame summary shows "The application is CPU bound." for D1 and for c1, `<shots>/D1-01-summary.png`, `<shots>/c1-01-summary.png`). SPM says the card really is idle in those gaps: GPU-busy fraction **2.1%** (vs 105% inside command buffers), 0.18 MB PCIe, 40 MB fetch (35 MB of it in the one 3.5 ms gap at +33.45 ms). 12 gaps >= 1 ms make 36.72 ms; 36 gaps < 0.1 ms make 0.54 ms. Figure: `<shots>/drive2-D1-gaps.png` (red = idle while the submit call had not returned, violet = idle after it returned).

**Where the idle sits relative to the CPU hand-in** (`<exports>/gaps_<cap>.csv`; CPU stamps put on the GPU clock with the capture's clock-calibration pair, validated against RGP's own Enqueue duration, section 1). Each gap is cut at two moments of the submission that ends it: its first command-buffer stamp (the hand-in time of the earlier tools and RGP's "submit time"; "rule A") and the moment its `vkQueueSubmit2` call returned (first SIGNAL stamp of the same queue family; "rule B"):

| capture | idle (ms) | before the first command-buffer stamp | first stamp -> call returned | after the call returned |
|---|---|---|---|---|
| c1 | 7.72 | 2.38 | 3.18 | 2.16 |
| c2 | 6.57 | 0.00 | 0.99 | 5.58 |
| **D1** | **47.90** | **16.10** | **17.11** | **14.69** |
| D2 | 138.58 | 118.57 | 12.46 | 7.56 |
| D3 | 9.68 | 0.00 | 4.28 | 5.40 |
| D4 | 2.10 (in frame; RGP counts 9.54 incl. the pre-frame compute stray) | 0.00 | 0.00 | 2.10 |

Rule A "queued" = columns 4 + 5 (D1 31.81 ms); rule B "starved" = columns 3 + 4 (D1 33.21 ms); the 4.2 table uses rule B. **[fact]** The first column holds the title's own CPU time before it called submit and the wrapper's pre-loop work; the two cannot be separated (empty wait-only calls make the wait stamps unreliable, section 8).

**[fact] Why the cut at the call's return.** In `sqtt_QueueSubmit2` (`mesa/src/amd/vulkan/layers/radv_sqtt_layer.c` 740-905) the wrapper (1) stamps WAIT records at call entry, (2) allocates the timed command buffers and timestamp slots for the whole submission, (3) loops over the command buffers stamping the CPU time of each *before* it builds the two timed command buffers for it, (4) calls the real `QueueSubmit2`, (5) stamps SIGNAL records after it returns. So the first command-buffer stamp is earlier than the real hand-in by the wrapper's loop over the submission plus the real call, and the SIGNAL stamp is when the call returned. D1 sub #42: first stamp -> last stamp 4.79 ms, last stamp -> call returned 0.31 ms, **GPU start 0.01 ms after the call returned**; RGP's Enqueue duration 5,106 us. Summed over a capture's submissions, first stamp -> call returned (stamp loop + the rest = last command buffer's wrapper work and the real call) costs c1 15.8 ms (10.0 + 5.8), c2 28.9 (16.5 + 12.4), D1 38.0 (18.1 + 19.9), D2 37.4 (25.6 + 11.8), D3 40.0 (26.4 + 13.6), D4 19.3 (7.8 + 11.6). **[inference]** 17.1 ms of D1's idle lie between the first stamp and the call's return, i.e. on the submitting thread inside the RGP wrapper and the real call, not in a card-side wait. The wrapper's per-command-buffer path runs only while a capture is active (`device->sqtt_enabled`, set in `radv_sqtt_start_capturing`, `tools/radv_sqtt.c` 712-726; pass-through test at `radv_sqtt_layer.c` 757-760), so part of this cost exists only in the captured frame.

#### 4.2 Where D1's idle sits

| slice of D1 | gaps | idle | starved (rule B) | after return |
|---|---|---|---|---|
| 0-22.8 ms (21 tiny submissions, 0.25 ms of card time together) | 21 | 22.50 ms | 16.29 | 6.21 |
| 22.8-83.1 ms | 57 | 25.40 ms | 16.92 | 8.48 |
| next submission = compute family (17 gaps) | 17 | 16.45 ms (34%) | | 5.91 |
| next = graphics, 1 command buffer (27 gaps) | 27 | 12.66 ms (26%) | | 2.23 |
| next = graphics, 2-9 command buffers (25 gaps) | 25 | 4.49 ms (9%) | | 0.99 |
| next = graphics, >=10 command buffers (9 gaps) | 9 | 14.30 ms (30%) | | 5.56 |

**[fact]** The first 22.7 ms of D1 hold 21 submissions (17 compute-family, 4 graphics), all tiny (0.25 ms of card time together), each preceded by a gap; the first heavy submission is #21 (9 command buffers, 1.54 ms) at 22.75 ms. Hand-in cost (first stamp -> call returned) summed over the capture: D1 38.0 ms of its 83.1 ms frame (79 submissions) vs c1 15.8 of 43.0 ms (34 submissions), +22.2 ms. **[fact]** By size: submissions with one command buffer D1 45 / 11.4 ms (median 0.14 ms each) vs c1 14 / 2.0 ms; with several command buffers D1 34 / 26.6 ms vs c1 20 / 13.8 ms. **[inference]** The extra tiny submissions cost the submitting thread about 9.5 ms in D1, the other ~13 ms come from 14 more multi-command-buffer submissions with longer wrapper loops (threads may overlap).

#### 4.3 Waits, signals, barriers before the gaps

- **[fact]** D1 has 79 waits (6 unique semaphores) and 159 signals (11 unique) against c1's 35 (5) / 74 (8). Waits by family (list-order attribution, see limits): graphics 63 = 60 on the queue's timeline semaphore `0x55558854a170` (which the graphics queue itself signals once per submission: 60 signals, an in-order chain the queue satisfies on its own) + 3 single-use ones; compute family 16 = 10 on one compute semaphore and 6 on another, each signalled only by compute submissions (10 and 6 signals). 70 of 79 submissions have a wait attached. Outside those chains D1 has three waits: sub #20 on a per-frame semaphore that #20 itself signals (gap 0.77 ms, after-return idle 0.28 ms); the last submission #78 (1 command buffer, 0.01 ms) on a semaphore no captured queue signals (host or swapchain acquire **[inference]**; gap 0.01 ms); and a trailing wait-only call after #78 on a semaphore #78 signals. 67 further graphics signals go to a semaphore nobody on the queues waits for (host waits, invisible to RGP). **No graphics-compute semaphore dependency exists in D1** (c1, c2, D2, D3, D4 have exactly one compute-signal -> graphics-wait pair each).
- **[fact]** The wait/signal records have a CPU stamp and a semaphore pointer only (`ac_rgp.c` 1332-1345: GPU timestamps "ignored for other queue events"; timeline values are not recorded), so a capture cannot show how long the card waited on a semaphore; the RGP views I opened (Frame summary, Barriers, Events > Wavefront occupancy and event timing, submission readouts) give counts and CPU-side times for waits and signals only.
- **[fact]** For the graphics gaps among the eight after-return ones (#37, #38, #67, #74) the awaited timeline semaphore has 19-56 earlier signals, so an earlier value can satisfy it; the compute-family ones (#1, #4, #6) wait on semaphores with 0-4 earlier signals (first uses). The only later signals inside the gap come from the submission itself or later ones of the same family (e.g. #4: sub #5 at +2.4 ms), and since values are not recorded it cannot be told which signal a wait needs.
- **[fact]** Barriers: **0.16% of the frame** (D1), 0.25% c1, 0.07% D2, 0.28% D3, 0.40% D4; 2,380 `vkCmdPipelineBarrier` events with drain times of microseconds; they sit inside command buffers, the gaps are between them (`<shots>/<cap>-03-barriers-top.png`). Barriers are not the cause.
- **[fact]** In D1 the after-return idle is concentrated before submissions that carry a wait: 14.60 of 14.68 ms (70 gaps) vs 0.08 ms before the 8 without. **[fact]** Elsewhere (after-return idle before a waiting submission): c1 0.69 of 2.17 ms (32%), c2 4.90 of 5.58 (88%), D2 3.83 of 7.56 (51%), D3 5.00 of 5.40 (93%), D4 2.08 of 2.10 (99%). **[inference]** Almost all submissions carry a wait, so it is a weak lead.

#### 4.4 Which submissions follow the largest gaps (`<exports>/gaps_D1.csv`)

| gap starts (ms) | gap (ms) | next submission | CPU stamp vs gap start | call returned vs gap start | idle after return | waits / signals |
|---|---|---|---|---|---|---|
| 2.36 | 5.91 | #4 compute, 1 cmdbuf, 0.01 ms | +0.53 | +2.15 | **3.76** | 1 / 2 |
| 29.06 | 4.34 | #37 gfx, 1 cmdbuf, 0.05 ms | +2.55 | +2.76 | 1.58 | 1 / 2 |
| 39.15 | 3.75 | #42 gfx, 25 cmdbufs, 8.05 ms (main scene) | -1.36 | +3.74 | 0.01 | 1 / 2 |
| 16.69 | 3.54 | #18 gfx, 1 cmdbuf, 0.00 ms | +3.13 | +3.53 | 0.01 | 1 / 2 |
| 33.45 | 3.50 | #38 gfx, 29 cmdbufs, 1.32 ms | -0.59 | +2.14 | 1.36 | 1 / 2 |
| 72.15 | 3.47 | #74 gfx, 31 cmdbufs, 5.37 ms | +1.37 | +2.86 | 0.61 | 1 / 2 |
| 60.70 | 3.31 | #67 gfx, 23 cmdbufs, 4.66 ms | -2.76 | -0.54 | **3.31** | 1 / 4 |
| 8.34 | 3.08 | #6 compute, 1 cmdbuf | +1.51 | +1.97 | 1.11 | 2 / 1 |
| 0.07 | 1.74 | #1 compute, 1 cmdbuf, 0.01 ms | +0.76 | +0.93 | 0.80 | 1 / 2 |
| 13.18 | 1.45 | #12 compute, 1 cmdbuf | +1.25 | +1.44 | 0.01 | 2 / 1 |
| 69.70 | 1.35 | #71 gfx, 1 cmdbuf | -0.92 | +1.33 | 0.02 | 1 / 2 |
| 21.47 | 1.28 | #21 gfx, 9 cmdbufs, 1.54 ms | +0.76 | +2.59 | 0.00 | 0 / 2 |

**[fact]** RGP's own readout for #4: Submit time 3,157.350 us, Enqueue 5,374.800 us, GPU 12.720 us (`<shots>/D1-08-compute-submission-click.png`); for #42 (QueueSubmit(25)): Submit 38,060.580 us, Submit duration 13,161.210 us, Enqueue 5,106.410 us, GPU 8,054.800 us (`<shots>/D1-07-submission-click.png`).
**[fact]** Eight gaps of >= 0.3 ms after the call returned make 13.06 ms of the 14.69 ms (largest: #4 3.76 ms, #67 3.31 ms, #37 1.58 ms, #38 1.36 ms, #6 1.11 ms).

#### 4.5 What the card is waiting on in the 14.7 ms after the call returned

**[to be verified]** RGP's data cannot answer it (no GPU wait duration, no host-side signals, no kernel timing), and the GPU-visible semaphore graph (4.3) has nothing external to wait for in these gaps. Candidates, none tested:
- **[hypothesis]** kernel-side dependencies of the job that RGP does not record: page-table updates or buffer moves (executed on the SDMA engine) for resources the submission references; the title creates resources while driving (1.1-2.2 k texture uploads per frame), and the job cannot start until those fences signal although `vkQueueSubmit2` has returned;
- **[hypothesis]** the DRM scheduler pushes the job late because the CPU worker that releases it is starved while all cores are busy (RGP itself calls D1 CPU bound);
- **[hypothesis]** a timeline value that the title advances from the host (`vkSignalSemaphore` or a D3D12-style fence signal, not recorded by RGP) late; this would need the queue's own timeline semaphore to be host-signalled too, which the file cannot show;
- **[hypothesis]** Mesa's threaded submit (`vulkan/runtime/vk_queue.c` 1055-1160: a queue switches to a submit thread when a wait is not yet pending, after which `QueueSubmit2` returns before the kernel submit), selected only for devices in *assisted* timeline mode (`vk_device.c` 224-251; env `MESA_VK_ENABLE_SUBMIT_THREAD`); with native timeline syncobjs, expected on this kernel but not checked, submits are immediate and this does not apply.
Decisive next measurement: kernel trace over a D1-like drive (`amdgpu_cs_ioctl` / `amdgpu_sched_run_job`, buffer-move and VM-update events, `dma_fence` events; listing tracefs needs root here, so the exact tracepoint names are unverified), joined to the gap list above by time.

### 5. Q4 - what driving adds that standing does not

| | c1 | c2 | D1 | D2 | D3 | D4 |
|---|---|---|---|---|---|---|
| events (RGP) | 10,812 | 10,713 | 13,331 | 12,172 | 12,463 | 13,820 |
| `vkCmdCopyBufferToImage` | **38** (counted) | <=369 (in Other) | **1,280** | **684** | **1,147** | **2,187** |
| `vkCmdPipelineBarrier` | 1,832 | 1,845 | 2,380 | 2,055 | 2,585 | 2,100 |
| DrawMeshTasksIndirectEXT / DrawMeshTasksEXT | 3,703 / 1,485 | 3,692 / 1,412 | 4,103 / 1,732 | 3,128 / 1,566 | 2,426 / 1,240 | 3,581 / 1,563 |
| DispatchIndirect / Dispatch | 1,286 / 1,076 | 1,285 / 1,065 | 1,377 / 1,156 | 1,372 / 1,162 | 1,613 / 1,313 | 1,221 / 1,097 |
| DrawIndexedIndirect | 368 | 369 | in Other | 818 | 657 | 917 |
| submissions (gfx + compute) | 34 (33+1) | 36 (33+3) | **79 (62+17)** | 35 (33+2) | **57 (46+11)** | 34 (33+1) |
| submissions < 100 us on the card | 14 | - | 54 | - | 28 | 13 |
| command buffers (gfx + compute) | 275 | 277 | 340 (323+17) | 281 | 326 (315+11) | 279 |
| waits / signals (unique) | 35 (5) / 74 (8) | 35 (5) / 76 (8) | **79 (6) / 159 (11)** | 35 (5) / 80 (8) | 59 (7) / 116 (11) | 35 (5) / 70 (8) |
| compute-family card time (all its command buffers) | ~0 | ~0 | 0.2 ms | ~0 | 0.3 ms | ~0 |

Sources **[fact]**: RGP Event statistics (`<shots>/<cap>-02b-eventstats-crop.png`), the c1 count from RGP's event tree filtered to `vkCmdCopyBufferToImage` and OCR'd over the scrolled list (`<shots>/t10-c1-eventtree-copy.png`, ids in `<exports>/c1-CopyBufferToImage-event-ids.txt`), queue structure from the file decode (matches RGP's Frame summary in every capture). c2's copy count is only bounded: its table lists the same top rows as c1 (7th row 369 events).

- **[fact]** **Texture uploads are the new work:** 30-57x more `vkCmdCopyBufferToImage` than c1 (D2's 684 is 18x), in `CopyBatch` groups (c1's ones are in `CommandList > CopyBatch`, same structure). They run on **both** families: in D1 23 timeline columns of compute-queue copies (all in the first 17 ms) and 47 of graphics-queue copies; D3 16 / 69; D4 0 / 62; D2 0 / 11 (queue colour in the filtered timeline, `<shots>/<cap>-05-filter-4-*.png`). They cost card time ~0 (compute-family command buffers 0.2-0.3 ms in total) and little PCIe (section 2.2). **[inference]** The extra small submissions are probably the upload batches: D1's 17 compute-family submissions all fall in the first 22.7 ms, where its compute-queue copies are; I did not tie each submission to its copy events, so how much of the +45 is uploads is not established.
- **[fact]** **No transfer/DMA queue in any capture:** the queue table holds 1 universal + 4 compute queues (`rgpfile.py` output). **[fact from source]** RADV's RGP queue timing only wraps graphics and compute queues (`is_gfx_or_ace`, `radv_sqtt_layer.c` 744-760), so a transfer queue would not be recorded even if the title used one.
- **[fact]** The compute-family submissions have no wave data in RGP: the Async compute lane of the occupancy graph is empty in all captures (`<shots>/D1-04-events.png`); **[inference]** RADV traces the graphics queue only.
- **[fact]** Many small submissions: D1 has 79 (c1 34); 45 of D1's have a single command buffer (28 graphics + 17 compute; c1 14 = 13 + 1) and 54 are no longer than 100 us on the card (c1 14). Hand-in cost of the one-command-buffer ones: median 0.14 ms, 11.4 ms in total in D1 vs 2.0 ms in c1 (4.2). D4 shows that 2,187 copies alone do not create extra submissions (34, same as standing); D1 / D3 do (45 / 23 more).
- **[fact]** Nothing else is added on the card: the same 9-10 large submissions, mesh/dispatch mix within +-20% of standing counts (D1 4,103 vs 3,703 indirect mesh draws).

### 6. Q5 - drive #2

**[fact]** Not readable by RGP 2.7.1: opening a copy shows "The profile "<captures>/work/D2.rgp" could not be loaded." (`<shots>/D2-orig-01-after45s.png`; no crash, the process stayed up with 1 GB resident). The original is untouched (sha256 equal).

**[fact] Why.** The chunk chain breaks right after the loader-events chunk (file size 1,116,419,884; the chain expects the next chunk at 845,830,716):

- the 16 bytes there are not a chunk header; they are one loader-event record (type 0, base 0x8000575b8600, code-object hash 0xb5705f82e1982a29 twice, time stamp 0x8b843fc46f) and then a PSO-correlation header (size 6,170,240);
- the PSO chunk is likewise 88 bytes (one PSO record) longer than declared; its end is 852,000,996 but the queue chunk starts at 852,001,084;
- from there the file is clean: queue events (398 records), clock calibration, 4 SQTT desc + data chunks, derived SPM, ending exactly at EOF;
- declared counts: loader events 70,115, PSO 70,116; actual 70,116 and 70,117.

`rgpfile.py` resyncs (4 KB scan for a believable header) and decodes the rest; `rgpfix.py SRC DST` copies and raises the two counts (+1 record, +40 / +88 bytes in `size_in_bytes`): the copy chains to EOF with 17 chunks and **opens in RGP**: 35 submissions (33+2), 281 command buffers, 13 sync primitives, frame duration 178,576.530 us, GPU idle 79.25%, 12,172 events, overhead 224.11 MB (`<shots>/D2fix-01-summary.png`, whole-frame counters `<shots>/D2fix-06b-selall-crop.png`).

**[fact] Cause in the writer** (`ac_rgp.c` ~1256-1295): the loader-events and PSO chunks write the header `record_count` first and then walk the live list with `list_for_each_entry_safe` without a lock; a pipeline created by another thread during the ~1 s dump adds one record to each list (D1 holds 67,429 loader events and 67,429 PSO records; D2 declared 70,115 and 70,116). The title creates pipelines continuously (code-object database 714 / 843 / 919 / 933 MB in D1-D4 vs 197 / 280 MB in c1 / c2), so the race can recur. **[inference]** Fix: snapshot or lock the lists, or back-patch the counts after writing (as the code-object and derived-SPM chunks already do). Not applied (read-only task).

**[fact] D2 as a frame.** Card work is normal: busy 36.29 ms, 192.6 MB PCIe raw (181.8 MB as RGP shows it), same big pass (PSOs present, 47.1 MB burst). The extra idle (138.6 ms, of which 131.0 ms "starved") is the title not handing in work: its second command buffer was stamped at -2.7 ms; the next submission with command buffers is a compute one stamped at 117.3 ms; the only queue records in between are an empty call (wait at 1.76 ms, signals at 1.8 ms) and signal-only calls at 3.1, 3.2, 21.7 and 55.6 ms (queue events 10-16, read with `rgpfile.py`). RGP's axis starts at the first CPU stamp (-3.69 ms on my scale), so its "Submit time" for that compute submission, 121,014.790 us, is 117.32 ms on mine, and its Enqueue duration of 3,162.780 us equals my stamp-to-GPU-start lag (`<shots>/D2fix-07-compute-submission-click.png`). **[inference]** The ~120 ms is outside the Vulkan submit path (calls were being made, none was held); what the title's submitting thread did in that time is not visible in RGP **[to be verified]**. **[hypothesis]** Pipeline creation: the code-object loader chunk holds one record per pipeline created since process start: 67,429 in D1, 70,116 in D2, 74,232 in D3, 74,305 in D4 (the title keeps creating pipelines while driving: +2.7 k between D1 and D2 (31 s), +4.1 k between D2 and D3, +0.07 k after), so a creation burst around D2 is consistent with a hitch there, but nothing in the file ties the stall to it. D2's 178.6 ms is not a normal frame time of the title.

### 7. What this says for the work

1. **[inference]** Do not spend effort on PCIe for the driving frames: it is lower than standing, bursts are the same size class and rate, and the extra idle is not link time. The remaining PCIe lever is still p6's: the big mesh pass and the other mesh draw groups read system memory at ~10-14 GB/s; moving those buffers to VRAM would remove their bursts in driving frames as well (their PSOs are the same).
2. **[inference]** D1's 83 ms is a submission-path frame as captured: 79 submissions; 38 ms of the frame (c1: 15.8 of 43.0) is spent between each submission's first command-buffer stamp and its call's return, about half of it (18.1 ms) in the RGP wrapper's stamp loop, and 17.1 ms of D1's 47.9 ms idle lie in exactly that window. That wrapper path runs only while a capture is active, so the captured frame overstates what the card loses in a normal frame. To size the real loss, count submissions per frame without the layer (host log) and cut the tiny ones (45 of D1's 79 have one command buffer, 54 are <100 us on the card; the uploads could be batched).
3. **[to be verified]** The 14.7 ms after-return idle (and c1 / c2's 2-6 ms) is the only card idle not explained by the CPU hand-in; it needs the kernel trace in 4.5.
4. **[fact]** Report the Mesa dump race (section 6) before the next capture session: 1 of the 4 driving captures hit it (the standing ones did not), and the capture was unusable in RGP.

### 8. Limits and what I did not check

- No PCIe read/write split (the counter is bytes sent and received); no per-event bytes (window sums only); event identity comes from RGP's GUI filters and the Event timing tree, the SQTT streams were not parsed.
- Event-presence percentages are upper bounds (a column is 20-97 us wide; D2's columns are 97 us).
- RGP whole-frame aggregates leave out SPM samples outside the gfx wave range, so they can be lower than raw sums (D2 by 5.6% for PCIe); local video memory in RGP aggregates is 0-13% below the raw sum in windows and 4-23% in the whole-frame D2 case, formula difference not identified.
- Clock mapping of CPU stamps uses the single calibration pair of each capture; it reproduces RGP's Enqueue duration to 0.01 ms in two submissions, but I did not check every submission against the GUI.
- Waits and signals are attached to submissions by queue family and list order. Empty calls (wait-only or signal-only submits) exist (D2: a wait+signal call and four signal-only calls before its first compute submission) and can move a wait onto a later same-family submission, so a wait-stamp-to-first-stamp interval is unreliable (in D2 it would suggest a 115 ms wrapper stall that is really an empty call at 1.76 ms). The numbers above rest on command-buffer stamps and on the first signal stamp of a submission; aggregate idle / starved totals did not change between list-order and family-aware attachment.
- c2 was not re-opened (numbers from p6); c2's `vkCmdCopyBufferToImage` is only bounded (<=369).
- The sources of D2's four untraced GPU-busy episodes and of the 7.88 MB burst at 66 ms are unknown.
- "Standing" here is c1 / c2 (a different session and save state than the drives); the spread inside standing is itself 12 MB in PCIe (200.1 vs 187.7) and 52% in the main-scene submission (124 vs 82 MB), so driving differences below ~10% are not meaningful.

### 9. Files

- Tools (new, `<tools>/` (local helpers, not in the repository)): `rgpfile.py` (decoder), `rgpdrive.py` (analysis), `rgpevents.py` (event presence), `rgpplot.py` (figures), `rgpfix.py` (repair copy), `rgp-view.sh`, `rgp-gui-pass.sh`, `rgp-gui-pso.sh`, `rgp-probe.py` (GUI drivers; an earlier helper that was lost is replaced by `rgp-view.sh` plus the pass scripts). Existing `rgpq.py`, `rgpgaps.py` untouched.
- Exports (`<exports>/`): `summary.json`, `rgpdrive-summary.txt`, `spm_bins_240us_<cap>.csv`, `episodes_ge8GBps_<cap>.csv`, `cmdbufs_<cap>.csv` (per command buffer: submission, queue, start / end, CPU stamp, PCIe / fetch / local / write bytes), `gaps_<cap>.csv`, `events_presence_<cap>.csv`, `events-presence-all.txt`, `gui-whole-frame-readings.csv`, `c1-CopyBufferToImage-event-ids.txt`, `sha256-originals-{before,after}.txt` (`<cap>` = c1, c2, D1-D4; D2 files come from the resynced original).
- Screenshots (`<shots>/`): per capture `<cap>-01-summary*.png` (Frame summary, queue timings, pies), `-02b-eventstats-crop.png`, `-03-barriers-top.png`, `-04-events.png`, `-05-filter-*.png` (event-type and PSO filters), `-06-selall.png` / `-06b-selall-crop.png` / `-06c-selection-panel.png` (whole-frame counters), `*-montage.png` (D3, D4, D2fix crops); narrow-window probes `<cap>-probe-*`; D1 `D1-07-submission-click.png`, `D1-08-compute-submission-click.png`, `D1-08-bigpass-zoom.png`; D4 `D4-08-bigpass-zoom.png`; D2 `D2-orig-01-after45s.png` (refused), `D2fix-01-summary.png`, `D2fix-07-compute-submission-click.png`, `D2fix-probe-66-67ms.png`; c1 reproduction `t02-selall-c1.png`, `t10-c1-eventtree-copy.png`; figures `drive2-pcie-timeline.png`, `drive2-D1-gaps.png`.
