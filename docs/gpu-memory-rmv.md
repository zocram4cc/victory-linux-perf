# Where GPU memory lives, measured with RMV (2026-11-30)

RMV capture of the open world on the reference box (RX 6900 XT 16 GB, Resizable BAR, PCIe 3.0 x16), with Series S play settings, written by RADV's exporter (`MESA_VK_TRACE=rmv`). How it was taken is in [profiling.md](profiling.md). The analysis below is reproduced as written by the analyst, with machine paths replaced by placeholders; a review follows it.

# RMV report: system-memory (GTT) residency in `<captures>/victory.exe_2026.11.30_13.59.01.rmv` (rmv2)

Tags: **[fact: X]** = read from screenshot/file X (index in section 8); **[inference]** = my reading, not directly shown by RMV; **[to be verified]** = needs data RMV does not have.

## 0. Method and scope

- **[fact: 23, 04]** RMV 1.15.1.6, GPU "AMD Radeon RX 6900 XT", 16.00 GiB GDDR6, Smart Access Memory enabled. Trace spans 0 to 96.2005 s (device creation to the trigger).
- **[fact: the capture script text]** The trace was written by Mesa/RADV's own exporter (`MESA_VK_TRACE=rmv`), not by AMD's RDP layer. Capture env: `VICTORY_UNIFIED_VRAM_MB=10240 VICTORY_PHYSICAL_TO_CARD=1 VICTORY_REC_BOUNDS=0 VICTORY_EARLY_ALL=1 VICTORY_SKIP_BINK=1`, exe `the diagnostics build of this repository`.
- Snapshot: **"Snapshot 0" at 96.200502 s = right edge of the timeline = trace end** **[fact: 03, 04]**.
- Heap/size numbers are GUI values read from screenshots. Everything else is computed from the CSV that RMV exports (Resource list, unfiltered, right-click "Save resources to disk": 127,529 rows, footer "Total resources 127,529 | Total size 95.50 GiB" **[fact: 05; csv]**).
- CSV sizes are 2-decimal KiB/MiB/GiB strings, so sums carry rounding error below 0.01 MiB per row. Creation times were OCR'd from Resource details and then checked by eye on montages 14 and 15.
- Not done: no RGP correlation, no per-page placement (RMV GUI does not expose it), no look at any other time than the trace end.

## 1. Bottom line

1. **[fact: 04, 17, csv]** Memory that RMV attributes to the **Host heap is 580.01 MiB** in 24 allocations: 21 dedicated buffer allocations (1x128, 3x64, 16x16, 1x4 MiB) plus 3 unbound 4 KiB ones. All 21 are Buffers. **No texture, render target, depth buffer, shader pipeline, command buffer or internal resource has a single committed byte in host memory** (CSV: committed host > 0 only for Buffers).
2. **[fact: 21, 22, 24, 25, csv]** **Nothing with a VRAM (Local) preference is resident in system memory**: 0 of 127,484 Local-preferred resources and 0 of 5,741 Local allocations have committed host > 0. What *is* not resident anywhere: 519 Local-preferred resources (328.90 MiB) show "Unmapped". The biggest is a **256.25 MiB CPU-mapped STORAGE_BUFFER|SHADER_DEVICE_ADDRESS allocation** created at 0.6755 s **[fact: 26, 27]**. RMV has no page-mapping events for it, so its real placement (BAR VRAM or GTT) is unknown **[to be verified in the runtime]**.
3. **[fact: 10, 12, 15, csv]** The only large host-resident memory in RMV's per-resource accounting is a group of **24 "orphaned" 3.75 GiB buffers** (preferred heap "-" = Unspecified, no parent allocation, all usage flags). Per-resource sum: **15.62 GiB committed host** (20 of 24 have host pages), 35.67 GiB local, 38.71 GiB unmapped. RMV's own carousel says 8.93 GiB host **[fact: 05]**. They are invisible to the Heap overview. **[inference]** They are overlapping windows over one ~49.75 GiB virtual pool; the per-resource committed numbers double count and are not reliable physical totals (section 4.5).
4. **[inference]** Candidates for per-frame GPU reads from GTT, by capacity: (a) host-bound pages of that pool, (b) the **128 MiB + 3x64 MiB Host buffers** (TRANSFER_SOURCE + UNIFORM/STORAGE/VERTEX/INDEX/INDIRECT/RAY_TRACING usage, created at 34.7 to 50.7 s). 128 + 64 MiB = 192 MiB = 201 MB, the same size as the observed 190-200 MB/frame: a coincidence worth one test, not evidence. **CPU-only staging/readback cannot be proven for any host buffer**: every one carries STORAGE and/or UNIFORM/VERTEX/INDEX usage.

## 2. Heap overview (Snapshot 0, 96.200502 s)

**[fact: 04, 19, 19a, 19b]** (bars show 2 decimals; their tooltips only describe the bar, no byte counts)

| Heap | Physical location | Total | Requested | Bound | Requested-not-bound | Allocations | Resources (by preferred heap) | Largest / mean allocation |
|---|---|---|---|---|---|---|---|---|
| Local (CPU-visible VRAM, SAM) | Video memory | 16.00 GiB | 8.41 GiB (~9.03e9 B) | 4.70 GiB (~5.05e9 B) | 3.71 GiB (~3.98e9 B) | 5,741 | 127,484 | 256.25 MiB / 1.50 MiB |
| Invisible VRAM | not shown: "Smart Access Memory is enabled" | n/a | 0 | 0 | 0 | 0 | 0 (CSV "Committed invisible" = 0 B for all 127,529) | n/a |
| Host (system memory / GTT) | System memory | 39.23 GiB | 580.01 MiB (608,186,368 B from the 24 allocation sizes) | 580.00 MiB | 12 KiB (3 empty 4 KiB allocations) | 24 | 21 | 128.00 MiB / 24.17 MiB |

- **[fact: 03]** Timeline tooltip at 96.2005 s: Local 8.41 GiB, Host 580.01 MiB, Invisible 0, Unspecified 0.
- **[fact: 05]** Carousel: Bound 5.27 GiB and Unbound 3.71 GiB "out of 8.97 GiB", which equals Local + Host requested (8.41 GiB + 580.01 MiB) within rounding. Unbound = 3.71 GiB, i.e. 44% of the requested Local memory is not bound to any resource.
- **[fact: 04]** Host heap properties: CPU cached Yes, CPU visible Yes, GPU cached Yes, GPU visible Yes. Its donut ("Committed Host memory grouped by Resource usage") is 100% Buffer.

Requested vs actual residency:

| Heap | Requested | Actually resident (CSV, resources whose preferred heap = this heap) | Not resident ("Unmapped") | RMV carousel "Committed" [fact: 05] |
|---|---|---|---|---|
| Local | 8.41 GiB | 4.62 GiB committed local, **0 B host** | 328.90 MiB | 28.94 GiB "out of 16.00 GiB" (above capacity: not physical) |
| Host | 580.01 MiB | 580.00 MiB committed host (all 21 buffers 100% host, 0 B local) | 0 | 8.93 GiB "out of 39.23 GiB" |
| Unspecified (24 buffers, in no heap row) | none | 35.67 GiB local + 15.62 GiB host (per-resource sums) | 38.71 GiB of 90.00 GiB | included in the two carousel numbers |

**[fact: 05, 04]** Heap overview and the carousel's type counts leave the 24 Unspecified buffers out ("Buffers (85)" = 64 Local + 21 Host); only the Resource list (127,529 = 127,505 + 24) includes them.

## 3. Was anything VRAM-preferred pushed to system memory?

**No**, by every RMV view:

- **[fact: csv]** Local-preferred resources: committed host = 0 B for all 127,484.
- **[fact: 21, 22]** GUI check: Resource list filtered to Local, sorted by "Committed host" descending: top rows are 0 bytes.
- **[fact: 24, 25]** Allocation explorer sorted by "Committed host" descending: exactly the 24 Host allocations come first (128 MiB, 3x64, 16x16, 4 MiB, 3x4 KiB); the next row is a Local allocation with 0.
- Host-preferred resources are 100% host (CSV: committed local = 0 for all 21).
- **[fact: csv]** Local-preferred resources that are not fully resident: 519 resources, 328.90 MiB unmapped (not "in host"; no placement known): one 256.25 MiB buffer (VA 0x800000a00000), one 24.00 MiB buffer (0x8021eba00000), two render targets (32.03 + 8.48 MiB), 457 command buffers (7.14 MiB), 58 shader pipelines (1022.75 KiB).
- **[fact: 27]** The 256.25 MiB buffer (resource 7782422732523700876): preferred Local, Unmapped 100%, flags `STORAGE_BUFFER | SHADER_DEVICE_ADDRESS (8224)`, History: allocated 128.25 MiB, CPU Mapped, freed; allocated 256.25 MiB, CPU Mapped, freed; created 0.675520 s, allocated 256.25 MiB, bound 0.675584 s, CPU Mapped. Compare **[fact: 28]**: an ordinary Local buffer has "Physical memory mapped to VRAM" events, **[fact: 29]** a Host buffer has "Physical memory mapped to host" events. This one has neither, so RMV cannot say VRAM vs GTT. **[inference]** It is a CPU-written table-like buffer (CPU mapped, storage + device address); if the runtime's descriptor/record tables are buffers like this, this is the allocation whose placement is worth confirming in the runtime.

## 4. System-memory residents

### 4.1 Host allocations (24) [fact: 16, 17, 18, 24]

| Count | Allocation size | Notes |
|---|---|---|
| 1 | 128.00 MiB | base 0x80249aa00000, 2 resources (Heap + Buffer at offset 0) |
| 3 | 64.00 MiB | 0x80240a800000, 0x802491600000, 0x802507600000 |
| 16 | 16.00 MiB | |
| 1 | 4.00 MiB | 0x802426c00000 |
| 3 | 4.00 KiB | 0x8001002b..., 0 resources, committed host 4 KiB each |

Sum 580.01 MiB. Every buffer allocation has the allocation's size and resource count 2; the parent allocation base equals the buffer's VA at offset 0x0 for all 21 **[fact: 14, 17]**. For the one inspected (0x802507600000, shot 29) the two resources are a "Heap" pseudo-resource and the Buffer.

### 4.2 Top 30 by size (host-resident = committed host > 0 or preferred Host; 41 resources in total)

Source: CSV (sizes, preferred heap, committed host/local, unmapped, usage flags) + Resource details (creation time, parent allocation) **[fact: csv, 14, 15, details-*.tsv]**. Ties: the 3.75 GiB group by committed host descending, then 16 MiB ties in VA order. Type is Buffer for all.

| # | Resource id | Size | Preferred heap | Committed host | Committed local | Unmapped | Created (s) | Usage-flag class | Parent allocation |
|---|---|---|---|---|---|---|---|---|---|
| 1 | 9997943047653950163 | 3.75 GiB | - | 1.58 GiB | 2.17 GiB | 0 B | 0.864 | ALL16383 | none (Orphaned) |
| 2 | 10439677418980508337 | 3.75 GiB | - | 1.48 GiB | 967.63 MiB | 1.32 GiB | 0.857 | ALL16383 | none (Orphaned) |
| 3 | 13018184872202601155 | 3.75 GiB | - | 1.44 GiB | 1.96 GiB | 352.00 MiB | 0.859 | ALL16383 | none (Orphaned) |
| 4 | 18353269118443979476 | 3.75 GiB | - | 1.38 GiB | 2.37 GiB | 0 B | 0.864 | ALL16383 | none (Orphaned) |
| 5 | 6748274468268802770 | 3.75 GiB | - | 1.28 GiB | 2.47 GiB | 0 B | 0.863 | ALL16383 | none (Orphaned) |
| 6 | 9884957537726366408 | 3.75 GiB | - | 1.21 GiB | 1.48 GiB | 1.06 GiB | 0.860 | ALL16383 | none (Orphaned) |
| 7 | 13134626117111513793 | 3.75 GiB | - | 1.01 GiB | 1.90 GiB | 864.00 MiB | 0.859 | ALL16383 | none (Orphaned) |
| 8 | 8374836625452040912 | 3.75 GiB | - | 1009.44 MiB | 2.76 GiB | 0 B | 0.862 | ALL16383 | none (Orphaned) |
| 9 | 19510554662011599 | 3.75 GiB | - | 966.38 MiB | 1.78 GiB | 1.03 GiB | 0.862 | ALL16383 | none (Orphaned) |
| 10 | 10114384292562862801 | 3.75 GiB | - | 836.63 MiB | 2.93 GiB | 4.00 KiB | 0.863 | ALL16383 | none (Orphaned) |
| 11 | 8813115261797270203 | 3.75 GiB | - | 807.63 MiB | 856.38 MiB | 2.13 GiB | 0.858 | ALL16383 | none (Orphaned) |
| 12 | 12867505350600819293 | 3.75 GiB | - | 759.63 MiB | 461.63 MiB | 2.56 GiB | 0.652 | ALL16383 | none (Orphaned) |
| 13 | 1646072711845249749 | 3.75 GiB | - | 581.69 MiB | 1.28 GiB | 1.91 GiB | 0.865 | ALL16383 | none (Orphaned) |
| 14 | 11395078450000691904 | 3.75 GiB | - | 510.81 MiB | 1.00 GiB | 2.25 GiB | 0.858 | ALL16383 | none (Orphaned) |
| 15 | 11508063959928275659 | 3.75 GiB | - | 387.88 MiB | 668.12 MiB | 2.72 GiB | 0.861 | ALL16383 | none (Orphaned) |
| 16 | 3156193624119575245 | 3.75 GiB | - | 315.56 MiB | 420.44 MiB | 3.03 GiB | 0.861 | ALL16383 | none (Orphaned) |
| 17 | 2563779731191235321 | 3.75 GiB | - | 108.25 MiB | 2.33 GiB | 1.31 GiB | 5.615 | ALL16383 | none (Orphaned) |
| 18 | 1605954813902725057 | 3.75 GiB | - | 72.25 MiB | 3.68 GiB | 0 B | 7.488 | ALL16383 | none (Orphaned) |
| 19 | 10686223312163439350 | 3.75 GiB | - | 27.50 MiB | 419.50 MiB | 3.31 GiB | 5.615 | ALL16383 | none (Orphaned) |
| 20 | 6757312647122681892 | 3.75 GiB | - | 10.44 MiB | 3.74 GiB | 0 B | 12.677 | ALL16383 | none (Orphaned) |
| 21 | 4143367878303061637 | 128.00 MiB | Host | 128.00 MiB | 0 B | 0 B | 40.018 | ALL-TDST16381 | dedicated, 128.00 MiB |
| 22 | 7898122197926132066 | 64.00 MiB | Host | 64.00 MiB | 0 B | 0 B | 34.697 | ALL-TDST16381 | dedicated, 64.00 MiB |
| 23 | 16234154171815990771 | 64.00 MiB | Host | 64.00 MiB | 0 B | 0 B | 39.725 | ALL16383 | dedicated, 64.00 MiB |
| 24 | 12996662537679644338 | 64.00 MiB | Host | 64.00 MiB | 0 B | 0 B | 50.679 | ALL-TDST16381 | dedicated, 64.00 MiB |
| 25 | 9609277202042455052 | 16.00 MiB | Host | 16.00 MiB | 0 B | 0 B | 5.684 | TDST+STOR+SDA8226 | dedicated, 16.00 MiB |
| 26 | 16410188298410321346 | 16.00 MiB | Host | 16.00 MiB | 0 B | 0 B | 47.898 | TDST+STOR+SDA8226 | dedicated, 16.00 MiB |
| 27 | 6066823390738826322 | 16.00 MiB | Host | 16.00 MiB | 0 B | 0 B | 43.718 | ALL16383 | dedicated, 16.00 MiB |
| 28 | 6225190169361043214 | 16.00 MiB | Host | 16.00 MiB | 0 B | 0 B | 44.876 | TDST+STOR+SDA8226 | dedicated, 16.00 MiB |
| 29 | 17785994936114779631 | 16.00 MiB | Host | 16.00 MiB | 0 B | 0 B | 39.723 | ALL16383 | dedicated, 16.00 MiB |
| 30 | 17085421410052249653 | 16.00 MiB | Host | 16.00 MiB | 0 B | 0 B | 40.133 | TDST+STOR+SDA8226 | dedicated, 16.00 MiB |

Ranks 31-41 (all Host-preferred, 100% host, dedicated allocation of the same size): ten 16 MiB buffers (6600835787254965241 @40.298 s ALL-TDST16381; 5746542602824754838 @40.689 ALL-TDST16381; 8106766293212113268 @40.924 ALL-TDST16381; 10184905271856638601 @41.128 TDST+STOR+SDA8226; 12539706054931688412 @41.332 ALL-TDST16381; 13084701906889387405 @41.559 ALL-TDST16381; 17544552877123744659 @41.955 TDST+STOR+SDA8226; 13623950749007657244 @42.431 TDST+STOR+SDA8226; 2275363662128790699 @42.721 ALL16383; 2893227126071541578 @43.195 TDST+STOR+SDA8226) and one 4 MiB buffer (1199152223343657651 @43.464 ALL16383). The four orphaned buffers with 0 B host (9784763119011103096, 16956133716097237719, 6864715713177715416, 8604263380288537305) are not host-resident.

Usage-flag classes (RMV text, **[fact: csv]**):
- **ALL16383** = TRANSFER_SOURCE | TRANSFER_DESTINATION | UNIFORM_TEXEL_BUFFER | STORAGE_TEXEL_BUFFER | UNIFORM_BUFFER | STORAGE_BUFFER | INDEX_BUFFER | VERTEX_BUFFER | INDIRECT_BUFFER | TRANSFORM_FEEDBACK_BUFFER | TRANSFORM_FEEDBACK_COUNTER_BUFFER | CONDITIONAL_RENDERING | RAY_TRACING | SHADER_DEVICE_ADDRESS (16383)
- **ALL-TDST16381** = the same without TRANSFER_DESTINATION (16381)
- **TDST+STOR+SDA8226** = TRANSFER_DESTINATION | STORAGE_BUFFER | SHADER_DEVICE_ADDRESS (8226)
- All Create flags are None.

### 4.3 Totals by type for system-memory residency [fact: csv]

| Type | Resources | Size | Committed host |
|---|---|---|---|
| Buffer, Host-preferred (the Host heap) | 21 | 580.00 MiB | 580.00 MiB |
| Buffer, Unspecified/orphaned | 20 (of 24) | 75.00 GiB | 15.62 GiB (per-resource sum; 8.93 GiB carousel for the whole process) |
| Texture, Render target, Depth stencil texture, Shader pipeline, Command buffer, Internal | 0 | 0 | 0 B |
| **Total** | 41 | 75.57 GiB | 16.19 GiB (per-resource sum) |

Resource types "Descriptors", "Event", "Acceleration structure", "Work graph" do not occur in this trace at all (CSV has only the 7 types above, which matches the 127,529 total).

By usage-flag class, the 21 Host buffers split as **[fact: csv]**: ALL-TDST16381 8 resources / 336 MiB (1x128, 2x64, 5x16); ALL16383 5 / 116 MiB (1x64, 3x16, 1x4); TDST+STOR+SDA8226 8 / 128 MiB (8x16). Creation: one 16 MiB buffer at 5.68 s, the other 20 (564 MiB) between 34.70 s and 50.68 s **[fact: 14]**, i.e. during world load, not at init.

### 4.4 Host buffers and Local buffers are made alike [fact: csv]

Local-preferred Buffers (64) carry the same flag sets (20x ALL16383, 16x ALL-TDST16381, 16x TRANSFER_DESTINATION only, 9x STORAGE|SDA 8224, 2x none, 1x SDA 8192); the Host/Local split is a placement choice, not a different buffer kind.

### 4.5 The 24 orphaned 3.75 GiB buffers

**[fact]** Evidence: 10, 12, 14/15, csv.
- **[fact: details-unspecified-24.tsv, 14/15]** All 24: preferred heap "-" (Unspecified), "Fully mapped in preferred: No", commit type COMMITTED, **Parent allocation base address "Orphaned"** (red). Create flags None and usage ALL16383 for all 24 (csv). **[fact: 10]** On the one resource opened in full (12867505350600819293) the History has only "Resource created", "Resource bound", "Snapshot taken": no mapping events on the resource itself.
- Size 3.75 GiB each = 90.00 GiB total; VA windows start at 0x8001ebc00000 with a **2.00 GiB stride**, so adjacent windows overlap by 1.75 GiB. Union of the 24 ranges = 49.75 GiB (one contiguous range 0x8001ebc00000 to 0x800e5bc00000), overlap = 40.25 GiB. No other resource lies inside that range.
- Created: 20 within 0.638 to 0.866 s of device creation (the first second), then 5.615 s (x2), 7.488 s, 12.677 s. The four later ones have the least host (108.25, 72.25, 27.50, 10.44 MiB).
- Physical split per resource: unmapped 0% to 99.9%, host 0 to 1.58 GiB each; top 7 hold 9.38 GiB host, top 10 hold 12.13 GiB.
- Per-resource `committed local + host + unmapped` differs from size by up to 8.25 MiB (8,650,752 B).

**[inference]** Reading: sliding windows over one sparse/virtual pool (page bindings tracked by VA, no parent allocation). Because adjacent windows share pages, per-resource committed sums count shared pages up to twice; RMV's committed Local figure (28.94 GiB on a 16 GiB card, shot 05) confirms the accounting is not a physical map for this group. For host-resident bytes of the pool, take **8.93 GiB (RMV carousel) as the best RMV estimate and 15.62 GiB as the sum upper bound; neither is verified.** Either way it is 15x or more the 580 MiB the app requested from the Host heap, so these pages are not backed by Host-heap allocations RMV can see.

**[to be verified]** Whether these 24 buffers are "the title's own large memory pools" that the VRAM-move experiments covered. RMV names are opaque ("Resource <number>"); the experiment owner should check whether the experiments changed the *page* placement inside this VA range (RMV cannot show per-page placement), given the capture env had `VICTORY_UNIFIED_VRAM_MB=10240`.

## 5. VRAM split (Local-preferred resources = the Heap overview "Local") [fact: csv, matches 04 donut proportions]

| Type | Resources | Size | Committed local | Share of committed | Unmapped |
|---|---|---|---|---|---|
| Texture | 37,399 | 1.62 GiB | 1.62 GiB | 35.2% | 0 B |
| Buffer | 64 | 1.68 GiB | 1.41 GiB | 30.5% | 280.25 MiB |
| Render target | 286 | 765.87 MiB | 725.36 MiB | 15.3% | 40.51 MiB |
| Shader pipeline | 84,377 | 664.96 MiB | 663.96 MiB | 14.0% | 1022.75 KiB |
| Depth stencil texture | 35 | 126.45 MiB | 126.45 MiB | 2.7% | 0 B |
| Command buffer | 5,322 | 112.64 MiB | 105.50 MiB | 2.2% | 7.14 MiB |
| Internal | 1 | 64.00 KiB | 64.00 KiB | 0.0% | 0 B |
| **Total** | 127,484 | 4.94 GiB | 4.62 GiB | 100% | 328.90 MiB |

Plus the 24 Unspecified buffers: 90.00 GiB virtual, 35.67 GiB committed local (per-resource sum), not part of any heap row. Bound 4.70 GiB of the 8.41 GiB requested Local. **[inference]** Per-frame traffic cannot come from these Local resources (VRAM); the whole texture/render-target/pipeline/command-buffer population is in VRAM.

## 6. Triage: per-frame GPU reads vs CPU-only

| Group | Resources | In system memory | Evidence | Triage |
|---|---|---|---|---|
| G1 orphaned pool windows (ALL16383) | 20 of 24 | 15.62 GiB sum / 8.93 GiB carousel | csv, 05, 10 | **Largest** candidate: all GPU-read usages set; 16 of the 20 were created in the first second. Whether the mesh/compute passes touch the host-bound pages is not visible in RMV. **[inference]** |
| G2 Host ALL-TDST16381 | 8 (128, 2x64, 5x16 MiB) | 336 MiB | csv | **Upload-style** (TRANSFER_SOURCE, no TRANSFER_DESTINATION) with UNIFORM/STORAGE/VERTEX/INDEX/INDIRECT/RT usage: the CPU can fill them and the GPU can read them directly. 128 + 64 MiB = 192 MiB is the same size as the observed 190-200 MB per frame (coincidence until tested). **[inference]** |
| G3 Host ALL16383 | 5 (64, 3x16, 4 MiB) | 116 MiB | csv | Read/write capable; role unknown |
| G4 Host TDST+STOR+SDA8226 | 8 x 16 MiB | 128 MiB | csv | GPU-written storage in GTT (PCIe writes) or readback-like; not provably CPU-only because of STORAGE |
| G5 Host 4 KiB allocations | 3 | 12 KiB | 17 | irrelevant |
| CPU-only staging/readback | none provable | - | no host buffer lacks GPU usage flags | RMV cannot separate roles |

**[inference]** RMV shows residency and requested usage flags, not access, and cannot tell GPU reads from GPU writes. Whether RGP's "PCIe bytes" counter includes writes was not checked **[to be verified]**.

## 7. Cheapest ways to settle it (suggestions, not verified)

1. Create the 128 MiB and 3x64 MiB Host-preferred buffers (G2/G3, 320 MiB) in device-local memory and re-measure RGP PCIe bytes per frame. A drop of about 190 MB identifies them.
2. For the pool (G1): have the runtime log which memory type backs each bound page range and, for the host-bound ranges, whether the mesh/compute passes read them. RMV only says Host vs Local per resource range.
3. Confirm the memory type of the 256.25 MiB CPU-mapped buffer (created 0.6755 s) in the runtime; RMV has no mapping record for it.

## 8. Evidence index

Screenshots are in `<shots>/`, files in `<exports>/`:
- 00, 01, 02, 03: timeline, snapshot creation (03 = "Snapshot 0 96.200502s", tooltip Local 8.41 GiB / Host 580.01 MiB). 04 = Heap overview. 19, 19a, 19b = heap overview crops/tooltips.
- 05 = Resource list + carousel. 06, 07, 08 = CSV export steps. 09, 10 = search + details of an orphaned buffer (Orphaned, Host 19.78%, Local 12.02%, Unmapped 68.20%).
- 11, 12, 13 = preferred-heap filter (Other = 24 rows, Host = 21 rows). 14, 15 = creation-time montages (Host 21, Unspecified 24); 45 crops in `details/`.
- 16, 17, 18 = Allocation explorer, Host allocations. 21, 22 = Local-preferred sorted by committed host. 23 = System information. 24, 25 = allocations sorted by committed host. 26, 27 = 256.25 MiB allocation and buffer details. 28 = Local buffer details (mapped to VRAM events), 29 = Host buffer details (mapped to host events).
- `snap0-resources-all.csv` (RMV export, 127,529 resources), `analysis-part1.txt`, `analysis-part2.txt`, `host-top30.md`, `details-host-21.tsv`, `details-unspecified-24.tsv` (OCR of Resource details).
- Reproduce: `rmv-view.sh (a local helper, not in the repository) open <trace>` then `snapshot`, `csv <out.csv>`, `summary <csv>`, `close`. Tested end to end on a trace copy (open 6 s; CSV has the same lines as the export above after sorting; both the "snapshot already present" and the "add snapshot" paths; no process left).

## 9. Side effects and disclosures

- **The capture file was modified.** RMV saves snapshots into the .rmv: `<captures>/victory.exe_2026.11.30_13.59.01.rmv` grew from 173,287,263 to 173,287,305 bytes (+42 bytes, "Snapshot 0" at 96.200502 s); memory events untouched [inference: record is appended]. RMV also wrote an identical `.rmv.bak`, which I removed. The script opens a copy by default.
- An early `--help` probe of the RMV binary ran with the session's `DISPLAY=:0` for up to 20 s before `timeout` killed it, so an RMV window may have flashed on the user's display; no trace was loaded.
- RMV created/updated its own settings file `<home>/.RadeonMemoryVisualizer/RmvSettings.xml` (window size, last-opened path); left in place.
- My Xvfb :78 and RMV were killed; `<tmp>/i19/gpu.lock`, the title, Wine and Proton were not touched.

## Review

Checked after the analysis, against the code of this repository and vkd3d-proton's.

- **The 24 orphaned 3.75 GiB buffers are the runtime's mirror chunks.** [inference, strong] `um::CHUNK` is `0xf000_0000` (3.75 GiB) and `um::STRIDE` 2 GiB, exactly the size and spacing of the group: the title's address space is cut into chunks of 3.75 GiB, one every 2 GiB, each a virtual buffer whose ranges point at the pools' pages ([unified-memory.md](unified-memory.md#how-the-driver-shows-one-page-twice)). Their host-bound pages are the title's memory pools in RAM. Of those, the write-combined 297 MB pool, moved to the card, saved 1.8 ms a frame; card-only copies of the 3977 MB and 1162 MB pools changed nothing; the smaller pools are read on the processor every frame and cannot move ([unified-memory.md](unified-memory.md#pools-of-physical-pages)). Their per-resource sums double count, as the report says: adjacent chunks overlap by 1.75 GiB.
- **The Host buffers are not D3D12 upload heaps.** [fact] vkd3d-proton logged `Topology: HVV usage is allowed, using DEVICE_LOCAL | HOST_COHERENT for UPLOAD` on the reference box (`VKD3D_DEBUG=info`, 2026-11-30): upload heaps are already in VRAM, so the 580 MiB in the Host heap was asked for as system memory on purpose. By default the runtime does that in one place, `Host::shared_buffer` (CPU-mapped write-back memory that shaders read and write), which the host copies of title memory in `shadow.rs` use, among others; `Host::texture_staging` does it only with `VICTORY_TEXTURE_STAGE_L0=1`. **Tested, not the source:** with `shared_buffer` made in a GPU upload heap (VRAM the processor maps), standing scene, alternated with the default: medians 31.8 and 32.2 ms against 32.5 and 31.8 ms, p99 44.5 and 40.6 against 50.5 and 38.5 ms, no device lost. The switch was removed.
- **Nothing asked for in VRAM had committed bytes in system memory.** [fact, from the report] 328.90 MiB of VRAM-preferred resources is unmapped, though, including a 256.25 MiB CPU-mapped storage buffer whose placement RMV does not record [to be verified].
- **Where the PCIe bytes come from is still open.** [hypothesis] Left after these tests: the title's smaller pools, which the processor rewrites and the card reads every frame (they cannot move: [unified-memory.md](unified-memory.md#pools-of-physical-pages)), and shader stores into title memory in RAM, which the RGP counter counts as well.
