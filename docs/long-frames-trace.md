# Long frames while streaming: timeline and kernel trace (2026-11-30)

Frames of 100 ms or more in a repeatable streaming scene, the camera turned without pause (the rig's camera sweep, see [profiling.md](profiling.md#camera-sweep)), on the reference box (RX 6900 XT, PCIe 3.0, Ryzen 7 5800X3D, kernel 7.3, Series S play settings). Two runs: one with the timeline kept only around long frames (`VICTORY_TIMELINE_LONG`), one with a kernel trace of the GPU scheduler and amdgpu (`ktrace.sh`, see [profiling.md](profiling.md#kernel-trace)). The analysis below is reproduced as written by the analyst, machine paths replaced by placeholders (`<runs>`, `<tools>`: local run folders and helper scripts, not in the repository); a review follows.

## Long frames (≥ 100 ms) in the camera-sweep scene: what they are made of

Scope: read-only analysis of existing runs (`sw-tl` timeline windows, `sw-kt` kernel trace; same build, `victory.exe` sha256 `58612099eb12cc06`, same scene script `sweep.sh`). No repo edits, no game runs.
Certainty tags: **[fact]** read off the data or code, **[inference]** follows from facts but was not tested directly (the global scale's "deduction"), **[hypothesis]** plausible, unverified, **[to be verified]** needs data I cannot get here.

### 0. Findings in short

1. **[fact] The six long frames in the five timeline windows (100.5, 121.5, 104.0, 151.6, 110.4, 136.8 ms; 724.8 ms in all, 120.8 ms a frame against 59.4 ms for the other 54 frames of the same windows) are CPU-side waits, not card waits.** The title's present thread (628) is blocked 97–99 % of each (1,734 of its 1,739 samples in these frames are inside `ntdll`, i.e. a wait), on title thread 620 (42–118 ms a frame) and, in five frames, on our submit lane (20–68 ms). No cause "the card …" is among the 24 largest of any of the six chains; the other frames have 4.3 ms of it each.
2. **[fact] The +61 ms a long frame has over a normal one is spread over our side's paths, not the title's job threads.** (Chain time by cause, ms a frame, long vs other: the title's mapping calls 12.6 and the write-watch fault handler 12.4 vs 0.7 and 0.4, **+23.9** together; uploads-ahead workers un-spanned 16.0 vs 1.3, **+14.7**; list calls 12.6 vs 4.7, **+7.9**; submit steps 13.8 vs 3.5, **+10.3**; texture refresh 5.4 vs 0.9, **+4.5**; scheduler wake latency +2.6; the card −4.3.) The title's own job threads are 33 ms of *every* frame (+1.1 in long ones), except thread 620 in two frames (74.8 and 58.8 ms against 15.6 ms typical).
3. **[fact] No single cause: the six frames are three different kinds.** Two are the upload path (uploads-ahead worker 25.5 and 70.6 ms on the chain, with submit steps, texture refresh and list calls). Two are the memory-mapping path (a 57.8 ms write-fault span fully overlapped by another thread's 57.8 ms `XMemMapPhysicalPages`; 70.7 ms of `XMemMapPhysicalPages` plus a 27 ms fault that eight title job threads and eight DirectStorage requests wait out and leave within 0.4 ms of its end). Two are title thread 620 running 59–75 ms un-spanned.
4. **[fact] The kernel-side hold exists and is large, but it is a constant, not what makes a frame long.** Every job of the process waits in the scheduler between CS ioctl and run: gfx p50 29.3 / p90 49.1 / p99 65.5 / max 79.1 ms; compute p50 7.5 / p90 38.9 ms, in every second of the 30 s. The gate is a kernel-owned SDMA entity (361 K jobs, 12 K/s; 73 % of its arrivals find ≥ 200 jobs queued), which spends **18.25 s of the 30 s stalled at its head on the completion of a gfx job of the process** while the process's gfx jobs wait on it (lock-step). Inside the long frames the card's idle share rises from 36 % to 69 %, but it is *starved* (nothing queued) 51 % against 20 %, *held* (a job queued, not run) 18 % against 17 %.
5. **[inference] The hold reaches a frame wherever our code blocks on a card round trip.** The uploads-ahead workers' copy jobs take p50 20–22 / p90 42 / max 63 ms from CS ioctl to signalled, 99 % of it queue→run; 272 of their 289 jobs have the kernel SDMA entity as last dependency and start 9 µs (median) after it completes; the workers' un-spanned stretches in the timeline (19–46 ms) match that. 13.3 % of the long-frame time (96 ms; 70.6 ms in one frame) is exactly this wait.
6. **[inference] The kernel's VM-update stream and the mapping-path stalls have one source: the title's page-mapping churn.** 6,008 `amdgpu_vm_bo_update`/s, 90 % of them exactly 64 KiB (16 pages), 15.8 GB of address space re-validated in 30 s, half of the updates on ranges updated ≥ 10 times in 30 s; 2 SDMA jobs per update. In long frames the rate is 38 % higher (p = 0.001).
7. What to try on our side: §3.4.

### 1. Method and where each number comes from

**Timeline (`tl-files/long.{106,114,121,128,141}`)**: five windows of 12 frames (13 presents), 60 frames, 6 of ≥ 100 ms (one more 0.1 ms double-present frame counts among the others). `timeline/report.rs` gives, for every frame (present to present), the *chain* the present came out of: what the presenting thread did since its last wait ended, then what the thread (or the card) that ended that wait did, and so on back to the previous present; the `.txt` prints the 24 largest causes of each. I summed those by cause group (`longframes-txt.py`; groups are regexes on the cause name). What the chain does not carry I took from the `.json` (`longframes-json.py`): per-thread spans and waits in the frame, who ended each wait (flow arrows exist only for waits ≥ 0.1 ms), the card's submission stamps, the samples. I first tried to redo the chain from the json with the thread of each part kept; it diverged from the runtime's on frame 1 (the json has no wake events, so short waits lose their waker) and was dropped, so *thread* attributions below are from per-thread accounting, not from the chain.

**Kernel trace (`sw-kt/ktrace.txt`, 30.02 s between its markers, 2,191,685 events, `entries-in-buffer = entries-written`: no overrun)**: parsed once (`ktrace-load.py`, 5 s) into per-job tables keyed by fence `context:seqno` (queue, run, done, `add_dep`, `unschedulable`), plus buffer and VM events (`ktrace-sched.py`). The process is client 8754 (the only client whose gfx jobs come from `vkd3d_queue`); its entities are the gfx one (context 93097) and four compute rings. All kernel-owned jobs on the SDMA rings (client ids 2^64−2/−3/−4) share one entity, context 93062 (360,388 of 396,070 jobs queued); "kernel SDMA entity" below is that one.
**Alignment** of the trace with the log's `a long frame ms=N` lines (written at the present that ends the frame, so the frame is [utc−N, utc]): the marker carries the UTC read just *before* `tee` wrote it, so mono = utc − start_utc + start_mono − δ with δ the unknown lag. I swept δ = 0, 15, 30, 60 ms: the long frames' contrast is largest at 15 ms (idle-starved 51 %), holds over 0–30 ms and blurs at 60 (§2.10). Twelve of the 132 long frames of the run lie wholly inside the window (14 touch it); they cover 1.46 s = 4.9 % of it. The kernel trace and the timeline windows are different runs of the same scene (0.82 frames ≥ 100 ms a second in both runs' tables), so they are compared by distributions, never frame by frame.

**Definitions** (from `timeline/*.rs`, `queue/behind.rs`): *the lane* = `victory-submit`, our submitting thread; *the line* = its job queue (submissions, presents, signals, waits, page-mapping closures). *Outside our spans on T* = thread T was in none of our spans and in no wrapped wait: title code, or a blocking call we do not wrap (calls into vkd3d, Wine syscalls). *Woken, not running yet* = from the wake to the waiter running (scheduler latency). Sampling covers only the title threads that call `ExecuteCommandLists`/`Present`: here only thread 628.

### 2. Findings per question

#### Q1 Timeline: what a long frame is made of

##### 2.1 The six frames

Present thread waits: ms in waits of thread 628, by who ended them (json flow arrows). Chain: largest causes of the runtime's chain, ms.

| window / frame | ms | 628 waited on | chain (largest causes) | what it is |
|---|---:|---|---|---|
| 106 #1 | 100.5 | 620 59.1, lane 27.1 | uploads-ahead 1 un-spanned 25.5; submit: lists' steps 25.4; texture refresh 20.9; long list call 11.5; line wait 3.4 | upload / submit path |
| 106 #3 | 121.5 | lane 67.9, 620 42.5 | uploads-ahead 0 un-spanned 70.6; long list call 26.1; lists' steps 14.1; texture refresh 5.4 | upload path; lane polling 54 ms |
| 114 #4 | 104.0 | 620 70.4, lane 19.5 | write-fault handler 46.8; woken-not-running 11.3; 11 title job threads un-spanned 28.4 + title-main 3.1; long list call 5.6 | mapping path |
| 121 #7 | 151.6 | 620 117.9, lane 21.9 | `XMemMapPhysicalPages` 70.7; fault handler 27.3; lists' steps 16.9; sweep 15.6; woken 4.3 | mapping path |
| 128 #6 | 110.4 | 620 91.2, 816 17.5 | thread 620 un-spanned 74.8; woken 8.4; 820 un-spanned 7.5; Sleep with no waker 6.6 | title thread |
| 141 #9 | 136.8 | 620 77.8, lane 50.3 | 620 un-spanned 58.8; long list call 29.5; woken 9.3; Sleep 8.6; lists' steps 6.7; lane polling 70 ms | title thread (+ list calls) |

[fact] for the columns; the last column is my reading of the dominant causes.

##### 2.2 Summed over the six, against the other 54 frames

Chain time by cause group (`longframes-txt.py`). "Excess" = long minus other, ms a frame.

| cause group | long: ms (share) | a long frame | an other frame | excess |
|---|---:|---:|---:|---:|
| title job threads, un-spanned | 203.8 (28.1 %) | 34.0 | 32.9 | +1.1 |
| uploads-ahead workers, un-spanned | 96.1 (13.3 %) | 16.0 | 1.3 | **+14.7** |
| `XMemMapPhysicalPages` / `CopyPageMappings` (title's calls) | 75.8 (10.5 %) | 12.6 | 0.7 | **+11.9** |
| write-watch fault handler ("a fault looked at") | 74.6 (10.3 %) | 12.4 | 0.4 | **+12.0** |
| a long list call (≥ 50 µs, our list API) | 75.3 (10.4 %) | 12.6 | 4.7 | +7.9 |
| submit: the lists' steps | 63.7 (8.8 %) | 10.6 | 3.1 | +7.5 |
| submit: the sweep | 15.6 (2.1 %) | 2.6 | 0.0 | +2.6 |
| texture refresh (our `a texture's refresh`, refreshes) | 32.2 (4.4 %) | 5.4 | 0.9 | +4.5 |
| woken, not running yet | 35.4 (4.9 %) | 5.9 | 3.3 | +2.6 |
| Sleep with nobody to wake it | 15.1 (2.1 %) | 2.5 | 1.6 | +0.9 |
| the card (running / not started / between) | 0.0 | 0.0 | 4.3 | −4.3 |
| kernel calls (VirtualProtect, VirtualQuery, VirtualFree, GetWriteWatch) | 2.5 (0.3 %) | 0.4 | — | — |

A typical (59 ms) frame is itself title-thread bound: 32.9 ms of it is time the chain spends on title job threads (620 alone 15.6 ms). [fact] for the sums. Six frames are few and lumpy (single events of 47, 59, 70, 71, 75 ms carry most of the excess), so the shares are indicative; the *kinds* in §2.1 are the robust part.

##### 2.3 Title code, by thread

[fact] On the chains, "outside our spans" on title threads is 203.8 ms (28.1 %): **thread 620: 133.8 ms** (two frames; 15.6 ms a frame in the others), then 492 9.4, 504 8.6, 820 7.5, 496 7.2, 500 7.2, 516 5.9, 508 4.0 (the same few threads recur in every frame; each ≤ 1.6 ms a frame elsewhere). Title-main (484) is 3.4 ms. Our own un-spanned threads: uploads-ahead 0/1 96.1 ms, lane 4.2 ms.
[inference] Are they the title's render/streaming threads? **No: they are its generic job pool.** 50 of the process's 136 threads share one entry point (title image `+0x2215ea1`), the present thread 628 among them; 620 wakes workers 812–828 and is woken by title-main 484, which wakes 612/528/532. The present thread waits for 620 (`WaitForSingleObject` at image `+0x56a0d` called from `+0x4e7f358`: 514 ms in 18 waits across the six frames). 620 itself waits mostly on title-main (99.4 ms in 121 #7, 25.0 in 114 #4, 19.8 in 106 #3; image `+0x23cf5b9`) and on workers (`+0x43c3d5d`/`+0x23cf4f2`, 5–10 ms each). Streaming is ours (`dstorage 0–7`, 1,616 thread-ms in the frames, in parallel, ≤ 1.2 ms on any chain).
[to be verified] **What 620 runs for 59–75 ms in frames 128 #6 and 141 #9**: it is not sampled (the sampler only watches threads that call `ExecuteCommandLists`/`Present`), its own spans are 0.1 ms, its recorded waits 31 ms of 110. It is title code or a blocking call the hooks do not see; the timeline cannot say which.

##### 2.4 Our spans: which dominate, on which thread

[fact] On the chains: uploads-ahead workers (un-spanned) 96 ms, long list calls 75 ms (list workers `victory-list-N`: 1,001.5 inclusive thread-ms of `a long list call` in these frames on them, 0.7 on any other thread), the lane's `submit:` steps 83 ms (lists' steps 63.7, sweep 15.6, other 3.4), texture refresh 32 ms, our mapping/fault paths 150 ms (§3.2). Worker pools carry most of the critical path; the lane carries about 11 % of it.
Whole-frame thread time (all threads, exclusive; not the critical path): lane `the line: a wait that is met` 293.5 ms (25–111 ms in every long frame), lane lists' steps 92.9, sweep 34.8, lane texture refresh only **15.6**; wide workers' texture refresh 58.1, uploads-ahead texture refresh 38.5.

##### 2.5 Is the submit lane blocked by texture work, or slow?

[fact] Neither mainly.
- Texture work on the lane is small (15.6 of 725 ms; 1.3–4.1 ms a frame). Of the lane's 254.7 ms of waits in the six frames, 142.5 are the 1 ms polls (below), 48.7 are ended by list workers, 22.6 by `victory-relay` (128 #6), 14.8 by title job threads, 7.5 by `victory-late-wait`; **texture workers end 3.0 ms** (wide workers 2.0, uploads-ahead 1.0).
- The lane's time per long frame (`longframes-json.py`): `the line: a wait that is met` 43.0 / 26.6 / 48.5 / 110.6 / 39.5 / 25.4 ms; lists' steps 25.4 / 14.1 / 11.8 / 16.9 / 18.0 / 6.7 (3.1 ms in an ordinary frame: slow CPU steps); sweep 19.2 and 15.6 in two frames (0.01 normally); **1 ms polling waits** with no waker 54 / 15 / 70 ms in three frames.
- [inference, from the code] The polling is `Lane::serve` re-looking at the line every 1 ms while it "stands at something the CPU may write without a call of ours": an unmet wait on a memory value the title writes. The lane is *idle behind the title* there, not slow.
- [inference, from the code] `the line: a wait that is met` is the label of every line job that is not a submission, a join, a present or a signal, and the arms for waits and values do nothing in `go()`; what takes 25–111 ms under that name is `Job::Map`: the title's `CopyPageMappings` applied on the lane (`queue.rs` → `behind::map` → `host.queue_drained(planned)`: lock the host queue until vkd3d's queue thread has drained, then the mappings). It runs 3.8 times a frame in window 106; the kernel trace has 3,380 non-CS ioctl episodes on the lane in 30 s (113 a second) holding 77 % of its VM updates (§2.9).

##### 2.6 Waits, and kernel calls

[fact] Woken, not running yet: 35.4 ms (4.9 %), 5.9 ms a long frame against 3.3 ms in other frames (a CPU-contention signature; the process has 136 threads and the sampler spins a core). Sleep with nobody to wake it: 15.1 ms (620 in 128 #6 6.7 ms; another 8.6 ms in 141 #9). 620 also waited 6.6 ms on our own xmem lock (`hle::modules::xmem::plan_aliases`, released by title-main, 106 #3), and in 121 #7 thread 512 waited 21.4 ms in `XMemMapPhysicalPages` for 612's call (same lock). Kernel calls the hooks time (≥ 20 µs: VirtualProtect/Query/Alloc/Free, GetWriteWatch): 2.7, 0.6, 5.1, 0.2, 1.0, 5.3 ms across *all* threads in the six frames; on a chain at most 1.6 ms. Syscalls Wine makes inside the title's mapping calls are not wrapped and not seen.

#### Q2 Kernel trace

##### 2.7 Per job: queue → run (`ktrace-sched.py`)

| class (jobs, rate) | queue→run p50 / p90 / p99 / max, ms | run→done p50 / p99, ms |
|---|---|---|
| kernel SDMA entity (360,388; 12,007/s) | **30.2 / 45.5 / 67.1 / 78.4** | 0.024 / 0.089 |
| process gfx (18,436; 614/s) | **29.3 / 49.1 / 65.5 / 79.1** | 0.80 / 11.4 |
| process compute (6,506; 217/s) | 7.5 / 38.9 / 56.7 / 70.2 | 0.056 / 0.42 |
| other clients (compositor etc.; 4,852) | 0.0 / 0.4 / 11.5 / 34.7 | 0.10 / 1.5 |

[fact] The hold is the same in every second: SDMA median per second 24.4 / 28.8 / 39.1 ms (min / median / max); vm updates per second 4,508 / 6,226 / 7,360; SDMA jobs per second 8,880 / 12,310 / 14,520. An SDMA job runs for 24 µs and waits 30 ms: 73 % of arrivals find ≥ 200 jobs already in the entity (p50 388, p90 983), and at one job per 83 µs (12 K/s) 388 jobs ahead are the 32 ms.
The timeline sees the same hold from the title's side [fact]: card start minus the return of `ExecuteCommandLists` p50 33.1 / p90 55.1 ms in the 823 submissions of other frames, 36.9 / 50.3 in the 94 of long frames; 15–17 submissions a frame in both (separate run, same distribution).

##### 2.8 What the delayed jobs wait on

[fact] by the time each job ran (dependencies that are job fences; `add_dep` in the trace):
- SDMA entity: 89 % ran < 1 ms after the previous job of the same entity (queue order), 5.8 % < 1 ms after a **process gfx** job completed, 3.7 % after a compute job.
- **Why the entity is slow: time between consecutive runs, 30.0 s = 7.20 s dispatching + 18.25 s stalled in 1,761 stalls (mean 10.4 ms) waiting for a job of the process's gfx entity** + 3.24 s on fences that are not jobs + 1.13 s empty + 0.17 s waiting on compute. When it dispatches, a ring takes a job every 14–23 µs with 2 in flight (88–91 % of runs find 2 jobs on the ring), so the slowness is the stalls, not the engine.
- Process gfx: 17,026 `add_dep` on its own previous job (cheap: pipeline sync on the ring), **16,699 on the kernel SDMA entity** (0.9 a job); 16.2 % ran right after an SDMA job completed (59.6 % right after its predecessor in the entity). Compute: 50 % ran right after an SDMA job (mean 24.9 ms in them), 41.5 % at once.
- The dependency is **mutual**: the SDMA entity depends 138,053 times on process gfx jobs and 169,702 times on compute jobs; `unschedulable` fired 12,706 times on 10,982 jobs: process gfx on unsignalled SDMA 2,520, SDMA on unsignalled gfx 2,373, SDMA on compute 1,716, compute on SDMA 2,191, compute on a fence outside the job table (context 93137) 2,460. [inference] A page-table update must wait for the users of the page tables (the process's in-flight jobs), and each new job waits for the update: gfx job n runs → update waits for n → job n+1 waits for the update. Not tested on the kernel's code.
- No dependency on a buffer move: see next.

##### 2.9 Buffer moves, creates, VM updates; clustering

[fact] 30 s: `amdgpu_bo_create` 3,332 (111 a second; 73 / 113 / 132 a second min/median/max): 3,295 in VRAM (936 MB, 31 MB/s, p50 160 KB, p90 640 KB, max 64 MB), 35 in GTT (205 MB, mostly 2 MB), 2 system; by thread: lane 2,209 (614 MB), list workers 878 (334 MB). `amdgpu_bo_move`: 6,416 events inside the markers: 3,295 first placements in VRAM (the creates) and 37 more in GTT/system, 3,048 frees from VRAM (102 a second, 17.6 MB/s) and 34 from GTT, and **2 real migrations** (system → GTT, 8 MB each): no eviction or migration traffic. Three creates ≥ 16 MB (one 67 MB BO each; one inside a long frame).
[fact] Not clustered at long frames (12 frames against 2,000 draws of 12 random windows of the same lengths): bo creates a second 93.9 vs 110.6 (p = 0.13), bytes created 60.3 vs 37.0 MB/s (p = 0.28; one 67 MB create).
[fact] **VM updates are the load, not buffer churn**: `amdgpu_vm_bo_update` 180,350 in 30 s (6,008/s, 55× the create rate), sizes 16 pages (64 KiB) 90 %, 32 pages 7 %; 15.8 GB of address space re-validated; 40,403 distinct ranges, the most-updated one 513 times; ranges updated ≥ 10 times take 50 % of the updates; flags 14 (r/w/x) 99 %. By thread: lane 106,165 (77 % of them in 3,380 non-CS ioctl episodes that also hold 2,119 of its creates and 164,123 queued jobs), `vkd3d_queue` 63,948 (74 % inside CS ioctls), uploads-ahead 9,298 (83 % inside CS ioctls). 361 K SDMA jobs / 180 K updates = 2 jobs an update [inference: they are the page-table updates].
[fact] ioctl episodes (events of one thread < 0.5 ms apart): lane 1.84 s of 30 s (6.1 %), longest 25.3 ms, CS episodes with up to 505 updates; `vkd3d_queue` 2.28 s (7.6 %), longest **36.5 ms**, up to 821 updates in one CS ioctl. 243 episodes ≥ 3 ms; 26 (11 %) lie in long frames that are 4.9 % of the time, ~17 ms of ioctl time a long frame.

##### 2.10 Around the long frames

[fact] Mean over the 12 long frames against 2,000 means of 12 random windows (two-sided p):

| | long frames | random | p |
|---|---:|---:|---:|
| vm updates / s | 8,378 | 6,063 | 0.001 |
| SDMA jobs / s | 16,544 | 11,966 | 0.002 |
| SDMA queue→run median, ms | 36.0 | 28.6 | 0.026 |
| gfx queue→run median, ms (jobs queued inside: p50 36.7 / p90 57.1 vs 29.2 / 48.8) | 42.9 | 31.6 | < 0.001 |
| `vkd3d_queue` CS ioctls / s | 414 | 805 | < 0.001 |

The card (process gfx ring: a job of the process run and not done = busy; idle with a job queued = *held*; idle with none = *starved*):

| | busy | idle, held | idle, starved |
|---|---:|---:|---:|
| long frames, δ = 15 ms | 31 % | 18 % | **51 %** |
| everything else | 64 % | 17 % | 20 % |

(δ = 0: 35 / 13 / 52 % against 64 / 16 / 20; δ = 30: 36 / 21 / 43 against 64 / 16 / 20; at δ = 60 the contrast blurs, 55 / 18 / 27.) The timeline's own card stamps give 32 % busy in long frames against 53 % in others.
[fact] So the *extra* idle of a long frame is starvation (the CPU hands work in late: half as many CS ioctls a second), while the *hold* is the same 17–18 % in both. The hold is higher in long frames by +7 ms (SDMA) / +11 ms (gfx): a worse hold, not a different one.
[fact] Upload workers' copies (their CS ioctl → fence signalled): `uploads ahead 0` p50 22.5 / p90 41.6 / max 62.9 ms (133 jobs), `uploads ahead 1` 19.9 / 41.8 / 57.8 (156), queue→run 99 % of it; lane's compute jobs 24.9 / 44.3 / 69.5. All 289 copy jobs go to compute rings; 272 of them have the kernel SDMA entity as their last dependency and ran 6 / 9 / 18 µs (p10 / p50 / p90) after its completion, none of them with the dependency already complete when queued.

#### Q3 The dominant causes, and what on our side could change them

##### 3.1 Verdict on the hypothesis ("kernel-side dependencies hold submitted jobs")

[fact] True as a standing condition: every submission is held ~30 ms (p90 49) behind a kernel SDMA entity that is itself blocked on the process's own gfx jobs 61 % of the time (18.25 s of 30 s), and the process's gfx jobs depend on that entity (16.7 K dependencies). It matches the RGP picture "submitted but not started, no Vulkan semaphore to wait on" (the dependencies are kernel fences on page-table updates); the RGP capture saw ~15 ms of it, this trace and the timeline's own card stamps agree on 29–37 ms median (a different capture and measure; [to be verified] that they are the same interval). [fact] It is **not** what distinguishes a long frame: the held-idle share is 18 % in long frames and 17 % elsewhere, the card is on none of the six chains, and the long frames' extra idle is CPU starvation.

##### 3.2 The dominant causes of the long frames, with numbers

1. **The memory-mapping path stalling title threads and the lane** — the title's `XMemMapPhysicalPages` (48.1 and 22.5 ms single calls, 70.7 ms on one chain), the write-fault handler (57.8 and 27.2 ms single spans; 74.6 ms on the chains), and the lane's page-mapping jobs (25–111 ms in every long frame). **[fact]** 150.4 ms of the chains (20.8 %), 23.9 of the +61 ms excess (39 %), the dominant cause of 2 of 6 frames; in 114 #4 the 57.8 ms fault on thread 500 is overlapped by 57.77 ms of `XMemMapPhysicalPages` on 496; in 121 #7 the 27.2 ms fault on 516 is waited through by eight title job threads (woken within 0.4 ms after its end, three of them by 516 itself) and by eight DirectStorage requests that started 1.5–6.3 ms into it and finish within 0.03–0.15 ms after it, about 17 µs apart. **[inference]** one shared lock (the address-space lock the in-tree note on lazy mapping names; our `xmem` physical lock; Wine's): nothing nested inside those spans is recorded, and unrelated threads leave the stall in a queue right after it.
2. **Synchronous card round trips taking the kernel hold** — the uploads-ahead path: the worker blocks in `SetEventOnCompletion` for each batch (≤ 16 MB / 64 textures) and a list needing a texture whose upload is pending waits in `listed()` (up to 1 s). **[fact]** 96.1 ms of the chains (13.3 %), +14.7 ms (24 %) of the excess, 25.5 and 70.6 ms in two frames; the workers' copy jobs take 20–60 ms from CS ioctl to signalled with the copy itself < 1 ms, and 272 of 289 start 9 µs (median) after a kernel SDMA job completes (§2.10). **[inference]** the workers' un-spanned stretches (19–46 ms) are these waits: the worker has nothing else to do between its submission and `SetEventOnCompletion`, and its recorded spans and waits do not cover them.
3. The remainder is our CPU steps being slower in long frames (list calls +7.9, lists' steps +7.5, sweep +2.6, texture refresh +4.5: 22.5 ms; scheduler latency +2.6) and the title's own thread 620 (2 frames).

The kernel's VM-update stream (§2.9) is the likely **common source** of 1 and 2 [inference]: 64 KiB ranges (the title's page size) re-validated 6 K times a second, most on ranges that change again within seconds, by the lane's mapping jobs and by the first CS ioctl after them (episodes of up to 36.5 ms with 821 updates on `vkd3d_queue`).

##### 3.3 Certainty summary

- [fact] the six chains and their causes; present thread blocked ≥ 97 %; the hold distribution; the SDMA entity stalls; the upload copy jobs' dependency on the SDMA entity; the 64 KiB update stream; no migrations; long-frame contrast.
- [inference] one shared lock behind 1; the hold as the cost of the uploads-ahead waits; Job::Map = `the line: a wait that is met`; the SDMA jobs being page-table updates; mutual dependency as the reason.
- [hypothesis] the update stream being fed by `CopyPageMappings`/`XMemMapPhysicalPages` remaps (size and page granularity match, rates not cross-checked: the timeline run has 42.6 `XMemMapPhysicalPages` calls a frame, the kernel run is another run).
- [to be verified] what thread 620 runs; the lock holder in the mapping stalls.

##### 3.4 What on our side could change them (each needs an A/B; metrics: `amdgpu_vm_bo_update`/s, SDMA queue→run, long frames/s)

1. **Mapping jobs off the lane and merged.** `Job::Map` holds the line for 25–111 ms in every long frame (3.8 a frame in window 106; the lane's non-CS ioctl episodes carry ~24 VM updates each in the kernel run). Run the mapping off the lane, or merge consecutive `CopyPageMappings` into one apply per submission, and skip a bind that repeats an identical mapping (50 % of updates are on ranges re-updated ≥ 10 times in 30 s). [hypothesis]
2. **Shorten what the title's mapping calls and the fault handler share**: `XMemMapPhysicalPages` calls of 22–58 ms and 21 ms waits inside it (`plan_aliases`, xmem physical lock) while faults wait. Instrument the lock holder first (a span around each lock hold). [hypothesis]
3. **Do not make a frame wait for an upload-ahead**: record the upload in the list when it is still pending instead of `listed()` blocking; make batches fewer and larger, since the hold is per submission (p50 21 ms) not per byte. [hypothesis]
4. **Keep pages the card never reads away from the card**: the in-tree note says a page shown at once costs the driver an entry no frame reads, and names `VICTORY_LAZY_CARD` (called broken there). Fewer VM updates would shorten the SDMA entity's queue directly. [hypothesis]
5. **Measure the unknowns first** (cheap, no behaviour change): sample thread 620 and the other job-pool threads (the sampler's list holds 4 threads and only 628 registers), give `Job::Map` its own span name, time `listed()` and the worker's `SetEventOnCompletion`.

### 4. Limits

- Six long frames; three kinds; shares are indicative. The runtime's chain is a critical path: a cause absent from it can still burn thread time (the lane's `a wait that is met`, 293 thread-ms, is off most chains).
- "Outside our spans" cannot separate title code from a blocking call we do not wrap; only thread 628 is sampled (99.7 % `ntdll`). Title image offsets above are image-relative, not resolved to functions.
- The timeline instrumentation (wrappers on every wait, a 4 kHz sampler suspending thread 628) perturbs: windows average 66 ms a frame against ~55 ms in the whole-run tables (`sw-tl` 58.5 vs `sw-kt` 54.8 ms, sweeping lines; ≥ 100 ms frames equal, 110 in 27 lines each).
- The kernel trace has no ioctl or VA-op events and no stacks: episodes are inferred from event spacing, "page-table updates" from `amdgpu_vm_bo_update` and the 2:1 job ratio; dependency classes are by timing (ran < 1 ms after the dependency's completion), not proof; ~4 K dependencies on contexts not in the job table (93137, 93083, 93099; probably timeline-syncobj fences) are unresolved.
- Alignment lag δ is unknown (swept 0–30 ms; best 15 ms); the process identity (client 8754) is inferred from the submitting threads.
- Separate runs: timeline and kernel numbers are compared as distributions only. `sw-ctl` (control) produced no table lines and was not used.

### 5. Reproduce

```
cd <runs>/tl-files
python3 <tools>/longframes-txt.py  long.106.txt long.114.txt long.121.txt long.128.txt long.141.txt
python3 <tools>/longframes-json.py long.106.json long.114.json long.121.json long.128.json long.141.json
cd <runs>/sw-kt
python3 <tools>/ktrace-sched.py ktrace.txt console.log      # parses in ~5 s; or ktrace-load.py -> .pkl
```
`ktrace-load.py` (parser), `ktrace-sched.py` (all kernel tables), `longframes-txt.py` (chain causes by group), `longframes-json.py` (per-thread tables, card lateness, samples). Run them niced when a measurement run is going (`the rig's measurement flag file`).

### Appendix: script outputs, verbatim

#### A. `longframes-txt.py` — the runtime chains by cause group (output)

```
6 frames >= 100 ms, 54 other frames in the same windows

long.106.txt frame #1: 100.5 ms
      25.51  outside our spans on 848 "uploads ahead 1"
      25.36  submit: the lists' steps
      20.94  a texture's refresh
      11.49  a long list call
       3.35  the line: a wait that is met
       1.99  outside our spans on 516 (victory-image-b99f876b74d4a77f+0x2215ea1)
       1.74  ExecuteCommandLists
       1.65  woken, not running yet
long.106.txt frame #3: 121.5 ms
      70.55  outside our spans on 844 "uploads ahead 0"
      26.11  a long list call
      14.08  submit: the lists' steps
       5.42  a texture's refresh
       1.19  outside our spans on 636 "victory-submit"
       0.58  the line: submissions joined
       0.49  woken, not running yet
       0.49  a job for another thread
long.114.txt frame #4: 104.0 ms
      46.84  a fault looked at
      11.26  woken, not running yet
       5.83  outside our spans on 496 (victory-image-b99f876b74d4a77f+0x2215ea1)
       5.61  a long list call
       5.21  outside our spans on 504 (victory-image-b99f876b74d4a77f+0x2215ea1)
       4.97  outside our spans on 492 (victory-image-b99f876b74d4a77f+0x2215ea1)
       3.51  outside our spans on 500 (victory-image-b99f876b74d4a77f+0x2215ea1)
       3.11  outside our spans on 484 "title-main"
long.121.txt frame #7: 151.6 ms
      70.73  the title's XMemMapPhysicalPages
      27.26  a fault looked at
      16.94  submit: the lists' steps
      15.58  submit: the sweep
       4.27  woken, not running yet
       2.57  a texture's refresh
       2.33  the line: a wait that is met
       2.24  outside our spans on 520 (victory-image-b99f876b74d4a77f+0x2215ea1)
long.128.txt frame #6: 110.4 ms
      74.76  outside our spans on 620 (victory-image-b99f876b74d4a77f+0x2215ea1)
       8.40  woken, not running yet
       7.52  outside our spans on 820 (victory-image-b99f876b74d4a77f+0x2215ea1)
       6.58  a wait nobody seen here ended (Sleep)
       2.88  outside our spans on 536 (victory-image-b99f876b74d4a77f+0x2215ea1)
       2.56  a long list call
       1.59  outside our spans on 828 (victory-image-b99f876b74d4a77f+0x2215ea1)
       1.36  the line: a wait that is met
long.141.txt frame #9: 136.8 ms
      58.75  outside our spans on 620 (victory-image-b99f876b74d4a77f+0x2215ea1)
      29.53  a long list call
       9.31  woken, not running yet
       8.55  a wait nobody seen here ended (Sleep)
       6.68  submit: the lists' steps
       3.49  outside our spans on 500 (victory-image-b99f876b74d4a77f+0x2215ea1)
       2.79  outside our spans on 516 (victory-image-b99f876b74d4a77f+0x2215ea1)
       2.01  a texture's refresh

long frames: 724.8 ms in all (120.8 ms a frame); other frames: 59.4 ms a frame
group                                                                           long: ms     % per long fr per other fr excess/fr
title job threads, un-spanned (title code or a blocking call we do not wrap)       203.8  28.1       33.97        32.88      1.09
uploads-ahead workers, un-spanned (vkd3d copy queue, detile)                        96.1  13.3       16.01         1.30     14.71
title's XMemMapPhysicalPages / CopyPageMappings                                     75.8  10.5       12.63         0.72     11.91
a long list call (our list API, >=50 us)                                            75.3  10.4       12.55         4.67      7.88
write-watch fault handler ("a fault looked at") / asking                            74.6  10.3       12.43         0.41     12.02
submit: the lists' steps                                                            63.7   8.8       10.62         3.08      7.53
woken, not running yet (scheduler)                                                  35.4   4.9        5.90         3.26      2.63
texture refresh (a texture's refresh, refreshes ...)                                32.2   4.4        5.37         0.86      4.51
submit: the sweep                                                                   15.6   2.1        2.60         0.01      2.59
Sleep with nobody to wake it                                                        15.1   2.1        2.52         1.61      0.92
the line: wait met / joined / present / submission                                   9.7   1.3        1.62         0.98      0.64
unlisted (not among the 24 largest causes of a frame)                                5.4   0.7        0.90         0.48      0.42
submit lane (victory-submit), un-spanned                                             4.2   0.6        0.71         0.37      0.33
submit: other steps                                                                  3.4   0.5        0.57         0.38      0.19
title-main thread, un-spanned                                                        3.4   0.5        0.57         0.13      0.43
ExecuteCommandLists / Present calls                                                  2.9   0.4        0.48         0.33      0.16
the card                                                                             0.0   0.0        0.00         4.34     -4.34

un-spanned time by thread (long frames, ms | per other frame):
     133.8 |  15.64  620 (victory-image-b99f876b74d4a77f+0x2215ea1)
      70.5 |   0.78  844 "uploads ahead 0"
      25.5 |   0.52  848 "uploads ahead 1"
       9.4 |   1.32  492 (victory-image-b99f876b74d4a77f+0x2215ea1)
       8.6 |   0.59  504 (victory-image-b99f876b74d4a77f+0x2215ea1)
       7.5 |   1.08  820 (victory-image-b99f876b74d4a77f+0x2215ea1)
       7.2 |   1.53  496 (victory-image-b99f876b74d4a77f+0x2215ea1)
       7.2 |   0.82  500 (victory-image-b99f876b74d4a77f+0x2215ea1)
       5.9 |   0.56  516 (victory-image-b99f876b74d4a77f+0x2215ea1)
       4.2 |   0.37  636 "victory-submit"
       4.0 |   0.85  508 (victory-image-b99f876b74d4a77f+0x2215ea1)
       3.8 |   0.50  512 (victory-image-b99f876b74d4a77f+0x2215ea1)
```

#### B. `longframes-json.py` — per-thread tables (output)

```
== per long frame: what the present thread waited for, the lane polling, kernel calls
win 106 #1   100.5 ms | present thread waits   97.8 ms [('620 (victory-image-b99f876b74d4a77f+0x22', 59.1), ('636 "victory-submit"', 27.1)] | lane 1 ms polls   0.0 ms (0x) | kernel calls [('VirtualProtect', 2.6), ('GetWriteWatch', 0.0), ('VirtualFree', 0.0)] = 2.7 ms
win 106 #3   121.5 ms | present thread waits  121.0 ms [('636 "victory-submit"', 67.9), ('620 (victory-image-b99f876b74d4a77f+0x22', 42.5)] | lane 1 ms polls  54.3 ms (51x) | kernel calls [('VirtualProtect', 0.4), ('GetWriteWatch', 0.1), ('VirtualFree', 0.0)] = 0.6 ms
win 114 #4   104.0 ms | present thread waits   99.7 ms [('620 (victory-image-b99f876b74d4a77f+0x22', 70.4), ('636 "victory-submit"', 19.5)] | lane 1 ms polls  15.0 ms (14x) | kernel calls [('VirtualProtect', 3.4), ('VirtualQuery', 0.9), ('VirtualFree', 0.8)] = 5.1 ms
win 121 #7   151.6 ms | present thread waits  151.4 ms [('620 (victory-image-b99f876b74d4a77f+0x22', 117.9), ('636 "victory-submit"', 21.9)] | lane 1 ms polls   0.0 ms (0x) | kernel calls [('VirtualProtect', 0.2), ('GetWriteWatch', 0.0)] = 0.2 ms
win 128 #6   110.4 ms | present thread waits  109.2 ms [('620 (victory-image-b99f876b74d4a77f+0x22', 91.2), ('816 (victory-image-b99f876b74d4a77f+0x22', 17.5)] | lane 1 ms polls   3.4 ms (3x) | kernel calls [('VirtualQuery', 0.4), ('VirtualProtect', 0.4), ('GetWriteWatch', 0.1)] = 1.0 ms
win 141 #9   136.8 ms | present thread waits  136.4 ms [('620 (victory-image-b99f876b74d4a77f+0x22', 77.8), ('636 "victory-submit"', 50.3)] | lane 1 ms polls  69.7 ms (66x) | kernel calls [('VirtualProtect', 3.6), ('VirtualQuery', 1.6), ('VirtualFree', 0.0)] = 5.3 ms

== exclusive span time by thread role, summed over the long frames (thread-ms; threads of a role run in parallel)
wall time of the long frames 725.0 ms
    1616.3  our streaming workers      streaming: a request
     543.6  our list workers           a long list call
     394.8  our list workers           list calls
     293.5  our submit lane            the line: a wait that is met
     131.5  title job threads          the title's XMemMapPhysicalPages
      92.9  our submit lane            submit: the lists' steps
      90.2  title job threads          a fault looked at
      70.1  other: victory-late-wait   resetting a host list
      58.1  our wide workers           a texture's refresh
      38.5  our upload workers         a texture's refresh
      34.8  our submit lane            submit: the sweep
      18.6  title main thread          the title's XMemMapPhysicalPages
      17.3  our heap-sync              the heaps' records, for a submission
      15.6  our submit lane            a texture's refresh

== the submit lane (victory-submit) in each long frame: spans / waits (ms)
  win 106 #1   100.5 ms: spans   93.3 [('the line: a wait that is met', 43.0), ("submit: the lists' steps", 25.4), ('submit: the sweep', 19.2), ('ExecuteCommandLists', 1.7)] | waits    6.3 [('WaitOnAddress', '484 "title-main"', 1.9), ('WaitOnAddress', '592 "dstorage 5"', 1.4)]
  win 106 #3   121.5 ms: spans   48.2 [('the line: a wait that is met', 26.6), ("submit: the lists' steps", 14.1), ("a texture's refresh", 4.1), ('work spread over threads', 0.6)] | waits   71.3 [('WaitOnAddress', 'nobody seen', 56.3), ('WaitOnAddress', '612 (victory-image-b99f876b7', 3.9)]
  win 114 #4   104.0 ms: spans   67.6 [('the line: a wait that is met', 48.5), ("submit: the lists' steps", 11.8), ("a texture's refresh", 2.5), ('submit: noting what is in the air', 1.1)] | waits   33.7 [('WaitOnAddress', 'nobody seen', 18.3), ('WaitOnAddress', '640 "victory-list-0"', 4.8)]
  win 121 #7   151.6 ms: spans  150.0 [('the line: a wait that is met', 110.6), ("submit: the lists' steps", 16.9), ('submit: the sweep', 15.6), ("a texture's refresh", 4.1)] | waits    0.5 [('WaitOnAddress', 'nobody seen', 0.3), ('WaitOnAddress', '584 "dstorage 3"', 0.1)]
  win 128 #6   110.4 ms: spans   62.9 [('the line: a wait that is met', 39.5), ("submit: the lists' steps", 18.0), ("a texture's refresh", 1.3), ('submit: waiting for flights it reads from', 1.1)] | waits   46.3 [('WaitOnAddress', '756 "victory-relay"', 22.6), ('WaitOnAddress', 'nobody seen', 5.7)]
  win 141 #9   136.8 ms: spans   36.7 [('the line: a wait that is met', 25.4), ("submit: the lists' steps", 6.7), ("a texture's refresh", 2.1), ('the line: submissions joined', 0.7)] | waits   96.6 [('WaitOnAddress', 'nobody seen', 71.1), ('WaitOnAddress', '752 "victory-late-wait"', 6.7)]

== the card: start minus the return of ExecuteCommandLists, long frames against the others
  long frames  n=  94 submissions: p50 36.9 p90 50.3 p99 77.6 ms; card busy by its timestamps 32% of the frame (mean of frames)
  other frames n= 823 submissions: p50 33.1 p90 55.1 p99 73.2 ms; card busy by its timestamps 53% of the frame (mean of frames)

== samples of the present thread inside the long frames, by module
  ntdll 1734 (99.7%), victory.exe 3 (0.2%), ? 2 (0.1%)
```

#### C. `ktrace-sched.py` — kernel trace (output)

```
2191685 events; trace 8665.106..8695.425, markers 8665.394..8695.410 = 30.02 s; process client 8754; contexts: gfx 93097, kernel SDMA 93062, compute [93135, 93101]

== jobs by class, and queue -> run delay (ms) / run -> done (ms)
  kernel SDMA entity             n= 360388 (  12007/s)  queue->run p50   30.2 p90   45.5 p99   67.1 max   78.4  | run->done p50  0.024 p90  0.061 p99  0.089
  process gfx                    n=  18436 (    614/s)  queue->run p50   29.3 p90   49.1 p99   65.5 max   79.1  | run->done p50  0.796 p90  5.103 p99 11.369
  process compute                n=   6506 (    217/s)  queue->run p50    7.5 p90   38.9 p99   56.7 max   70.2  | run->done p50  0.056 p90  0.216 p99  0.424
  kernel SDMA (other entities)   n=   4866 (    162/s)  queue->run p50    0.0 p90    0.2 p99    1.4 max   36.9  | run->done p50  0.031 p90  0.086 p99  0.139
  other clients                  n=   4852 (    162/s)  queue->run p50    0.0 p90    0.4 p99   11.5 max   34.7  | run->done p50  0.097 p90  0.458 p99  1.532

== what a job waited for (by the time it ran; dependencies that are job fences only)
  kernel SDMA entity: 360388 jobs
       89.0%   320662  mean delay  29.42 ms   ran within 1 ms after the previous job of its entity (queue order)
        5.8%    20959  mean delay  31.38 ms   ran within 1 ms of the completion of its last dependency (process gfx)
        3.7%    13333  mean delay  25.64 ms   ran within 1 ms of the completion of its last dependency (process compute)
        1.3%     4526  mean delay   0.40 ms   ran at once (<1 ms)
        0.3%      908  mean delay  26.34 ms   other
  process gfx: 18436 jobs
       59.6%    10990  mean delay  31.10 ms   ran within 1 ms after the previous job of its entity (queue order)
       16.8%     3101  mean delay  30.18 ms   other
       16.2%     2982  mean delay  28.78 ms   ran within 1 ms of the completion of its last dependency (kernel SDMA entity)
        5.8%     1073  mean delay  28.69 ms   ran within 1 ms of the completion of its last dependency (process gfx)
        1.6%      290  mean delay   0.16 ms   ran at once (<1 ms)
  process compute: 6506 jobs
       50.2%     3264  mean delay  24.90 ms   ran within 1 ms of the completion of its last dependency (kernel SDMA entity)
       41.5%     2697  mean delay   0.09 ms   ran at once (<1 ms)
        7.6%      496  mean delay  22.43 ms   ran within 1 ms after the previous job of its entity (queue order)
        0.7%       43  mean delay  14.64 ms   other
        0.1%        6  mean delay  22.97 ms   ran within 1 ms of the completion of its last dependency (process compute)
  SDMA entity: jobs already queued in it when a job arrives: p50 388, p90 983, 73% of arrivals find 200 or more

== the kernel SDMA entity: time between consecutive runs, by cause of the stall (stall = gap > 200 us)
  356625 jobs; dispatching (gaps <= 200 us) 7.20 s of 30.0 s
   18.25 s in   1761 stalls (mean  10.37 ms)  waiting for a job of process gfx
    3.24 s in   3690 stalls (mean   0.88 ms)  other (a fence that is not a job)
    1.13 s in    482 stalls (mean   2.35 ms)  queue empty (the next job arrived late)
    0.17 s in    319 stalls (mean   0.53 ms)  waiting for a job of process compute
  sdma1:   4434 jobs/s; run-to-run gap us p50/p90/p99 [23, 38, 669]; hw jobs in flight when run: {2: 120923, 1: 15939}
  sdma2:   7446 jobs/s; run-to-run gap us p50/p90/p99 [14, 33, 660]; hw jobs in flight when run: {1: 19604, 2: 203907}

== dependencies (add_dep) of the process jobs and of the SDMA entity: counts by the context depended on
   169702  kernel SDMA entity   depends on process compute
   138053  kernel SDMA entity   depends on process gfx
    17026  process gfx          depends on process gfx
    16699  process gfx          depends on kernel SDMA entity
     4044  process compute      depends on kernel SDMA entity
     2469  process compute      depends on a fence outside the job table (ctx 93137)
     1532  process compute      depends on process compute
      530  process compute      depends on a fence outside the job table (ctx 93083)
      506  process gfx          depends on a fence outside the job table (ctx 93099)
      499  process gfx          depends on a fence outside the job table (ctx 93083)
       13  process gfx          depends on process compute
        1  process gfx          depends on a fence outside the job table (ctx 94402)
  unschedulable events (a job was due and a dependency was not signalled):
  12706 events on 10982 jobs
     2520  process gfx          waits on unsignalled kernel SDMA entity
     2460  process compute      waits on unsignalled a fence outside the job table (ctx 93137)
     2373  kernel SDMA entity   waits on unsignalled process gfx
     2191  process compute      waits on unsignalled kernel SDMA entity
     1716  kernel SDMA entity   waits on unsignalled process compute
      506  process gfx          waits on unsignalled a fence outside the job table (ctx 93099)
      407  process compute      waits on unsignalled a fence outside the job table (ctx 93083)
      393  process gfx          waits on unsignalled a fence outside the job table (ctx 93083)

== per second over the 30 s: min / median / max
  vm            4508     6226     7360
  sdma          8880    12310    14520
  create          73      113      132
  createMB        18       29      161
  free            66       99      153
  freeMB           7       16       41
  SDMA queue->run median per second: 24.4 / 28.8 / 39.1 ms

== amdgpu_bo_move (from -> to; none = no old/new resource, i.e. created / freed) and amdgpu_bo_create
   none(new/freed) -> VRAM     n= 3295 (109.8/s)    936.2 MB ( 31.2 MB/s) size p50     160 KB p90     640 KB max  64.0 MB
              VRAM -> none(new/freed) n= 3048 (101.5/s)    528.2 MB ( 17.6 MB/s) size p50      80 KB p90     320 KB max  10.7 MB
               GTT -> none(new/freed) n=   34 (  1.1/s)    213.9 MB (  7.1 MB/s) size p50    2048 KB p90    8176 KB max  64.0 MB
   none(new/freed) -> GTT      n=   35 (  1.2/s)    205.5 MB (  6.8 MB/s) size p50    2048 KB p90    2048 KB max  64.0 MB
   none(new/freed) -> SYSTEM   n=    2 (  0.1/s)     16.7 MB (  0.6 MB/s) size p50    8176 KB p90    8176 KB max   8.0 MB
            SYSTEM -> GTT      n=    2 (  0.1/s)     16.7 MB (  0.6 MB/s) size p50    8176 KB p90    8176 KB max   8.0 MB
  bo_create by thread: victory-submit 2209 (614 MB), victory-list 878 (334 MB), vkd3d_queue 128 (1 MB), fluxer 76 (160 MB), uploads ahead 1 16 (0 MB)
  real VRAM<->GTT/SYSTEM migrations (from and to both a memory): 2

== amdgpu_vm_bo_update (a mapping of a buffer into the GPU address space is made valid)
  180350 updates (6008/s); pages (4 KiB) per update: 16: 162412 (90%), 32: 11982 (7%), 48: 1927 (1%), 80: 931 (1%); total 15.8 GB of address space; flags [(14, 177857), (138, 1697), (10, 792)]
  40403 distinct ranges; most updated 513 times in 30 s; ranges updated >= 10 times: 6743 (50% of updates)
  by thread: victory-submit 106165, vkd3d_queue 63948, uploads ahead 0 4694, uploads ahead 1 4604, victory-list 100

== ioctl episodes (events of one thread < 0.5 ms apart): where the kernel time of the submitting threads goes
  victory-submit-763496: 3907 episodes = 1.84 s (6.1% of the time), longest 25.3 ms; 527 contain a CS ioctl (vm updates in them p50 6 p90 164 max 505; ioctl episode ms p50/p99/max [0.25, 6.24]/7.6)
      vm updates: 24818 in CS episodes, 81347 in the other 3380 episodes (bo_creates in them: 2119; jobs queued in them: 164123)
  vkd3d_queue-763439: 4776 episodes = 2.28 s (7.6% of the time), longest 36.5 ms; 4437 contain a CS ioctl (vm updates in them p50 0 p90 4 max 821; ioctl episode ms p50/p99/max [0.27, 3.15]/36.5)
      vm updates: 29507 in CS episodes, 11675 in the other 339 episodes (bo_creates in them: 10; jobs queued in them: 22978)
  vkd3d_queue-763710: 1494 episodes = 0.71 s (2.4% of the time), longest 14.6 ms; 1440 contain a CS ioctl (vm updates in them p50 0 p90 40 max 530; ioctl episode ms p50/p99/max [0.17, 4.87]/14.6)
      vm updates: 18051 in CS episodes, 4715 in the other 54 episodes (bo_creates in them: 0; jobs queued in them: 9385)
  uploads ahead 0-763711: 149 episodes = 0.06 s (0.2% of the time), longest 4.3 ms; 133 contain a CS ioctl (vm updates in them p50 5 p90 96 max 317; ioctl episode ms p50/p99/max [0.14, 2.93]/4.3)
      vm updates: 4015 in CS episodes, 679 in the other 16 episodes (bo_creates in them: 0; jobs queued in them: 1354)
  uploads ahead 1-763712: 169 episodes = 0.07 s (0.2% of the time), longest 4.3 ms; 155 contain a CS ioctl (vm updates in them p50 5 p90 71 max 368; ioctl episode ms p50/p99/max [0.15, 3.52]/4.3)
      vm updates: 3659 in CS episodes, 945 in the other 14 episodes (bo_creates in them: 2; jobs queued in them: 1870)

== long frames in the log: 132 in all, 12 fully inside the trace window (delta 15 ms)
   t=  1.23..  1.34 s  108 ms
   t=  3.39..  3.55 s  161 ms
   t=  4.68..  4.80 s  122 ms
   t=  5.29..  5.41 s  117 ms
   t=  6.09..  6.25 s  156 ms
   t=  7.14..  7.24 s  104 ms
   t=  7.84..  7.96 s  119 ms
   t= 13.04.. 13.15 s  111 ms
   t= 14.92.. 15.04 s  118 ms
   t= 16.92.. 17.02 s  100 ms
   t= 25.47.. 25.60 s  135 ms
   t= 28.75.. 28.86 s  111 ms
  delta   0 ms, process gfx ring (1.46 s in long frames): busy / idle-held / idle-starved = 35 / 13 / 52 %  vs rest 64 / 16 / 20 %
  delta  15 ms, process gfx ring (1.46 s in long frames): busy / idle-held / idle-starved = 31 / 18 / 51 %  vs rest 64 / 17 / 20 %
  delta  30 ms, process gfx ring (1.46 s in long frames): busy / idle-held / idle-starved = 36 / 21 / 43 %  vs rest 64 / 16 / 20 %
  delta  60 ms, process gfx ring (1.46 s in long frames): busy / idle-held / idle-starved = 55 / 18 / 27 %  vs rest 63 / 16 / 21 %

== kernel quantities inside the long frames against random windows of the same lengths
   (mean of the long frames; mean of random single windows with their 5th..95th percentile; p = share of 2000 means of 12 random windows that are as extreme or more, two-sided)
  vm_updates_per_s   long frames    8378.2   random    6062.9   (2603.2 .. 10318.0)   p = 0.001
  sdma_jobs_per_s    long frames   16544.5   random   11965.9   (5124.3 .. 20466.3)   p = 0.002
  sdma_delay_ms      long frames      36.0   random      28.6   (9.0 .. 46.2)   p = 0.026
  gfx_delay_ms       long frames      42.9   random      31.6   (19.4 .. 51.3)   p = 0.000
  vkd3d_cs_per_s     long frames     414.4   random     805.4   (418.0 .. 1401.8)   p = 0.000
  bo_creates_per_s   long frames      93.9   random     110.6   (50.8 .. 173.1)   p = 0.126
  bo_create_MB_per_s long frames      60.3   random      37.0   (10.5 .. 55.5)   p = 0.284
  gfx job delay queued inside long frames: n=442 p50 36.7 p90 57.1 p99 66.1 max 71.6 ms
  gfx job delay queued elsewhere: n=17888 p50 29.2 p90 48.8 p99 65.4 max 79.1 ms
  ioctl episodes >= 3 ms: 243 (1211 ms), of them in long frames 26 (11%, 204 ms = 17 ms a long frame); long frames are 4.9% of the time

== latency of jobs by the thread that submitted them: CS ioctl -> fence signalled (ms), and how much of it was queue -> run
  uploads ahead 0  n=  133  CS->signalled p50 22.5 p90 41.6 p99 62.6 max 62.9   (queue->run p50 22.2 p90 41.5)
  uploads ahead 1  n=  156  CS->signalled p50 19.9 p90 41.8 p99 55.8 max 57.8   (queue->run p50 19.8 p90 41.8)
  victory-submit   n=  538  CS->signalled p50 24.9 p90 44.3 p99 60.7 max 69.5   (queue->run p50 24.8 p90 44.2)
  vkd3d_queue      n=23985  CS->signalled p50 28.9 p90 48.2 p99 66.0 max 79.8   (queue->run p50 27.1 p90 46.4)
  the upload workers' 289 copy jobs: 272 have the kernel SDMA entity as their last dependency; they ran 6 / 9 / 18 us (p10 / p50 / p90) after its completion; 0 had it complete before they were queued; rings: {'comp_1.3.1': 74, 'comp_1.2.0': 45, 'comp_1.2.1': 71, 'comp_1.1.0': 99}
```

## Review

Checked after the analysis, on the same scene (36 lines in the world each, the camera turning from 80 s; frames of 100 ms or more vary from 112 to 164 between identical control runs):

| Run | Mean | p99 (median of lines) | Frames ≥ 50 ms | Frames ≥ 100 ms |
|---|---|---|---|---|
| Controls (three runs) | 52.0, 54.8, 53.4 ms | 123, 147, 129 ms | 1,349, 1,317, 1,317 | 112, 164, 151 |
| `VKD3D_CONFIG=memory_allocator_skip_image_heap_clear` | 52.5 ms | 123 ms | 1,369 | 144 |
| `VKD3D_DISABLE_EXTENSIONS=VK_EXT_device_generated_commands` | 52.5 ms | 134 ms | 1,400 | 150 |
| `VICTORY_LAZY=0` (title memory mapped whole) | 54.2 ms | 133 ms | 1,390 | 225 |

- **vkd3d's clears of new memory are not the source** [fact]: skipping them for texture heaps changes nothing here, and in two hand-driven sessions it came out worse (197 → 313 frames of 100 ms or more, one pair).
- **Mapping title memory whole does not take the page-table work away** [fact]: with `VICTORY_LAZY=0` the long frames go up, not down.
- **The 29 ms between submission and run is the queue, not a kernel hold** [fact, runs um2-a/um2-b]: graphics jobs with no page-table update queued since the one before them wait as long (p50 29.5 ms) as those with updates in front (26.7 ms); the process simply runs about one card frame ahead of the card. Points 4 and 5 above read it as a hold behind the SDMA page-table stream; that part does not hold. What does: a page-table update that replaces a mapping waits for all of the process's work in flight (the kernel's `amdgpu_vm_clear_freed` syncs to the VM's reservation), and every later submission of the process, on any queue, waits for the latest update (`vm->last_update` in `amdgpu_cs_vm_handling`). So a copy-queue job is about a card frame late whenever mappings changed, which is all the time while streaming.
- **`amdgpu.vm_update_mode=3` is worse** [fact, run sw-vm3a, stopped after 17 lines]: page tables written by the processor put the cost on our threads: 67-85 ms frames while turning, preparing 33-42 ms a frame.
- **The ioctls themselves** [fact, a local counter in RADV's flush]: about 775,000 page-table operations of 64 KiB in a 36-line sweep, 22.6 s inside the ioctls, the longest flush 102 ms; on the submitting threads 100-120 ms a second (kernel trace: `victory-submit`, `vkd3d_queue`). Issuing them after the driver's lock instead of under it (so the title's threads mapping pages do not wait) changed nothing (221 against 163 frames of 100 ms or more, one pair) and was dropped.
- **The wait that reaches frames: uploads ahead** [fact]. `VICTORY_UPLOAD_AHEAD=1` (set by `run.sh` until now) puts the first upload of a texture on a copy queue; a list that records an upload of the same texture waits for that copy to land (`texture::ahead::listed`, up to a second), and the copy is a card frame late (above). Off, in the same session, back to back:

  | | Uploads ahead on (two runs) | Off (two runs) |
  |---|---|---|
  | Frames ≥ 100 ms | 163, 172 | 115, 103 |
  | p99 (median of lines) | 132, 143 ms | 124, 119 ms |
  | Mean | 51.1, 54.0 ms | 51.3, 51.0 ms |
  | Preparing a frame | 11.9, 11.6 ms | 14.1, 14.1 ms |

  Off, the uploads are recorded into the lists (2.5 ms a frame more preparing) and no frame waits for the copy queue. `run.sh` no longer sets it.
