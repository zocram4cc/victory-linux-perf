# Unified memory

How the title's memory reaches the GPU in this build, and the switches that change it. Code is cited by symbol (`um::pool` is `pool` in `crates/victory-gpu/src/um.rs`); `mesa.patch:N` is a line of `patches/mesa.patch`.

## The idea

An Xbox Series console has one pool of memory: the CPU writes a buffer and the GPU reads the same bytes. A PC has two, system RAM and the card's VRAM, joined by PCIe. A plain port copies every buffer and texture the title changed to the card every frame and reads the card's results back.

Here the title's memory is one set of physical pages with two views:

- the CPU view, at the address the title asked for;
- the GPU view, at a "mirror" address in the card's virtual address space.

A D3D12 buffer is opened over the GPU view, so a draw reads the title's bytes where they are. Nothing is copied for buffers that can be read in place. Copies remain the fallback (see [What is not read in place](#what-is-not-read-in-place)).

This needs a patched RADV (Mesa's AMD Vulkan driver), `patches/mesa.patch`, which `./setup.sh mesa` builds into `deps/mesa-inst`. It does not work on NVIDIA or with an unpatched driver; without the patch the runtime falls back to copies.

```mermaid
flowchart LR
  T[Title: XMemVirtualAlloc,<br/>XMemAllocatePhysicalPages,<br/>XMemMapPhysicalPages] --> X[victory-hle xmem:<br/>back / map / show_unified]
  X --> P[um::pool: VkDeviceMemory<br/>RAM, or ReBAR VRAM]
  P --> M[RADV alias map<br/>mesa.patch]
  M -->|dma-buf mmap at the title's address| C[CPU view]
  M -->|virtual BO, VA replace per chunk| G[GPU mirror view]
  G --> H[D3D12 heap and buffer over each chunk<br/>um::mirror_piece]
  H --> S[Shadow::placed: draws read in place]
  S -.not in place.-> K[host copy, refreshed from write watches]
  S -.shader writes.-> W[written ranges copied back to the title]
```

## The title's memory

- **Address space.** Title memory lives in `um::SPACE`, 4 MiB to 128 GiB. Title allocations start at 4 GiB; below 4 GiB is kept for the title's 32-bit requests (`crates/victory-hle/src/modules/xmem.rs`, `address_range`).
- **Pages.** The title's page is 64 KiB. Its page numbers count 4 KiB frames and must fit the title's 21 bits after a shift by 4. Freed numbers are given out again before they pass that limit (`xmem.rs`, `Pages::take`).
- **Backing.** Committed title memory of 64 KiB or more, and every physical page, is backed by a `VkDeviceMemory` pool (`um::pool`; called from `xmem.rs` `back` and `XMemAllocatePhysicalPages`). Each pool is allocated through `vulkan-1.dll` with an exportable handle.
- **RAM or VRAM.** A pool goes to VRAM only when all of these hold (`Um::memory`, `Um::card_memory`):
  - the allocation is write-combined (the title's protection bit `0x400`);
  - `VICTORY_UNIFIED_VRAM=1`;
  - the card has a `DEVICE_LOCAL | HOST_VISIBLE | HOST_COHERENT` memory type of at least 4 GiB (Resizable BAR on);
  - the VRAM pools stay under `VICTORY_UNIFIED_VRAM_MB`. A pool's bytes are counted against the cap before it is allocated, so two pools made at once cannot both pass it.

  Otherwise the pool is cached system RAM. Pools of physical pages are RAM too (`XMemAllocatePhysicalPages`), unless one of the switches below moves them. The `unified memory:` log line gives the MB made in RAM and in VRAM, the MB in VRAM now, and the MB left in RAM by the cap.

### Pools of physical pages

The title allocates its physical pages in a few large pools and maps them into its reservations, at more than one address if it likes. Each pool is one `VkDeviceMemory`; the card reads a pool in RAM over PCIe. Measured on the reference box (`VICTORY_PHYSICAL_CENSUS=1` logs, every 10 s, which pages of each pool were mapped where the title asked for write-combined memory, elsewhere, both or never):

| Pool | Mapped | What it means |
|---|---|---|
| 297 MB | only into a write-combined reservation of the GPU's | the card's hot buffers; the CPU barely reads it (6 MiB a run read back from the card once it is there) |
| 3977 MB | 1:1 into one cacheable view of the title's | read on the CPU: on the card, loading stalls; stays in RAM |
| 220 MB, 185 MB | cacheable reservations | stay in RAM |

- `VICTORY_PHYSICAL_TO_CARD=1` moves a pool to the card when the title's first mapping of it lands in a write-combined reservation (`Section::settle` in `xmem.rs`, `um::pool_to_card`, after lobomfz/VIctory-xmem `cd811c1b5`): here the 297 MB pool. The pool is replaced only while nothing of it is mapped or written yet, so no address of the old memory is held; its new window is then read through once (`lazy::warm_pool`). Measured with the same build back to back: 34.0 / 34.7 ms a frame without, 32.1 / 32.9 ms with.
- `VICTORY_PHYSICAL_VRAM_MB=<n>` makes pools of n MiB or more on the card whatever the title maps them as. With the 3977 MB pool on the card the title did not get through loading in 15 minutes: its CPU reads of that pool cross the BAR uncached. Only for experiments.

Both need what any VRAM pool needs (`VICTORY_UNIFIED_VRAM=1`, Resizable BAR) and stay within `VICTORY_UNIFIED_VRAM_MB`; a pool that does not fit stays in RAM.

**The other pools stay in RAM.** Measured on the reference box with diagnostic switches since removed (2026-11-30, the same scene before and after in one run):

- A copy of the 3977 MB pool, or of the title's own 1162 MB of committed memory, made on the card and shown to the card alone (the processor kept the RAM): no change in frame time (31.3 ms before and after), with the copy within the card's memory. [inference] The card does not read them much.
- The smaller pools copied the same way: the card was lost within seconds. [inference] The title rewrites them every frame, and a copy that is not kept up to date gives the card stale commands and arguments.
- The smaller pools made on the card from the start, for both the processor and the card: 82 MB no change, 194 MB 1.9 ms a frame slower, 258 MB and 220 MB loading crawled, 185 MB 255 ms a frame. The title reads them on the processor, through the BAR uncached.

## How the driver shows one page twice

The runtime passes a chained struct, `MEMORY_ALIAS_INFO_RADV`, to `vkMapMemory2` and `vkUnmapMemory2` (`um.rs`). The patch defines it in `radv_um.h`, with three flags (`mesa.patch:180-200`):

| Flag | Meaning |
|---|---|
| `ALIAS_SPACE` | declares the title's address range to the driver |
| `HIDDEN` | maps a page for the CPU but keeps it out of the card's view |
| `REVEAL` | shows a hidden page to the card |

For a real alias the driver exports the pool's buffer object as a dma-buf and `mmap`s it with `MAP_SHARED | MAP_FIXED` at the title's address (`mesa.patch:1009`). The CPU then sees the pool's physical pages where the title expects them.

On the GPU side the title's space is cut into chunks of 3.75 GiB, one every 2 GiB (`um::CHUNK`, `um::STRIDE`; `mesa.patch:220-234`). Each chunk is a virtual buffer object whose ranges are pointed at the pools' pages with `AMDGPU_VA_OP_REPLACE`. Holes read zeros from a 32 MiB read-only buffer. One arena reserves the GPU addresses of all chunks.

Mapping changes are recorded and applied to the GPU view at the next submission. No bytes are copied for them. [inference] Coherence between the CPU's stores and the GPU's reads follows from both views being the same physical pages; there is no separate synchronisation step for the bytes themselves.

**Lazy L2 writeback.** `RADV_LAZY_L2_WRITEBACK` (on unless `0`; `mesa.patch:14`) defers the card's L2 writeback after buffer barriers until a later access needs it.

## D3D12 on top

`um::mirror_piece` opens a D3D12 heap over each chunk's mirror and places one buffer over the whole of it. A title buffer then becomes a range of that buffer: `um::place_for` returns the buffer and the offset, and `Shadow::placed` (`crates/victory-gpu/src/shadow.rs`) binds it in place. The rules of opening heaps over existing memory, as measured, are in the header of `crates/victory-gpu/src/inplace.rs`.

`patches/vkd3d.patch` lifts vkd3d-proton's Resizable-BAR gate on the size of the shader-visible descriptor heap.

## Records: the card reads the title's view records

With unified memory the card also reads the title's descriptors where the title wrote them (`crates/victory-gpu/src/records.rs`; `VICTORY_RECORDS`, on unless `0`, and only with unified memory). A console view record is 16 bytes in title memory. The translator turns a shader's read of one into a lookup:

- A record carries a tag and the number of a row in the **table of places**: 2^20 entry rows and 2^22 shape rows of 16 bytes, 80 MiB. A row holds the view's title address, its length and the word of the host view that stands for it. The runtime writes a row when a view is made (`entry_made`, `shape_made`).
- Memory is then read **by address**: each mirror chunk is shown to shaders as one raw view and one unordered view, so a shader reaches any title byte without a per-buffer descriptor. The host views that records stand for live in one canonical host heap of 2^20 view slots.
- The table lives in a write-combined pool of the runtime's own (`um::own`), on the card when VRAM pools are allowed (`VICTORY_RECORDS_CARD`, on unless `0`), else in an upload heap. The CPU fills it with plain stores, fenced (`_mm_sfence`, `records::before_send`) before the card is given work.
- **Bounds.** A read through a record past the record's length reads zero (`Lower::at` in `crates/victory-shader/src/emit/lower.rs`), checked per dword as on the console: a scalar load that runs past the end still reads the dwords before it (lobomfz/VIctory-xmem PR #29). Clamped as a whole load, those dwords read zero and faces in close-ups tore.
- **Contract.** The table's layout is shared by the translator (`RECORDS_REVISION` and the record constants in `crates/victory-shader/src/emit/shader.rs`) and `records.rs`. Both must describe the same layout; the shader cache keys on the revision. A translator whose revision differs from the host's reads rows that are not there, and the picture goes black.

With `VICTORY_RECORDS=0` the runtime builds host descriptor tables instead, at a cost on the CPU each frame. Upstream reported a black 3D scene with records on, on an RDNA 3 card (lobomfz/VIctory-xmem issue #6); not seen on the RDNA 2 reference box.

## The CPU reading title memory on the card

Title memory in VRAM is reached by the CPU through the BAR, write-combined and uncached: stores are fast, plain loads cost a bus round trip each. The runtime's own reads of title memory (`host::read`) use streaming loads (`movntdqa`, `safecopy::read_wc`) for any range of 64 bytes or more that touches card memory, and fall back to a plain copy when that is refused. The title's own CPU reads are plain loads; that is why only pools the title maps write-combined, which it barely reads, go to the card.

## Lazy mapping

The title maps its physical pages one 64 KiB view at a time, about 100,000 of them, and touches few on the CPU. Making each one real costs a placeholder cut, a view mapped, and the process-wide address-space lock.

With lazy mapping (`VICTORY_LAZY`, on by default; `crates/victory-gpu/src/um/lazy.rs`) a mapping is a line in a table of the title's 64 KiB pages:

- **Bound:** the page belongs to a pool at this address. The card sees it at once.
- **Real:** the CPU mapping exists too. It is made on the title's first touch, from the fault handler.
- **Hole:** inside a reservation, with nothing bound.
- **Eager:** memory the title committed itself; laziness does not apply.

Copies made by the runtime go through each pool's window, so they never fault a pending page in. Pages the kernel is about to read or write are made real first. A pool's window is read through once at low priority when the pool is made, so the first touches do not each fault.

Lazy mapping needs the driver's `HIDDEN` and `REVEAL`. The runtime probes for them at start and maps whole pages as before when they are missing.

**`VICTORY_LAZY_CARD=1` is broken.** It also hides bound pages from the card until a binding asks for them. But the card reads pages nothing asks for: whole-chunk views of descriptor records, ray-tracing structure views, addresses computed in shaders. The driver keeps a hidden page's old mapping for the card. In a test, the ground and buildings went missing or black; the frame time dropped only because that work read nothing. Off by default; the processor side alone stays lazy (`card_lazy` in `um/lazy.rs`).

## What is not read in place

| Case | What happens | Default |
|---|---|---|
| Title buffer the card can read through its mirror | bound in place, no copy | on |
| Buffer that cannot be placed | host copy, refreshed from the 64 KiB pages written since the last copy (write watches) | fallback |
| Ranges the card writes | copied back to the title's memory after the submission | always |
| `VICTORY_UM_BIG_ON_CARD=1` | big buffers get a card copy instead | off |
| `VICTORY_GEOMETRY_COPIES=1` | vertex and index buffers through host copies | off |
| `VICTORY_CARD_SEND_HASHED=1` | card copies send only pieces whose bytes changed | off |
| `VICTORY_RECORDS_UNSHOWN_TABLES` | descriptor tables the card is not shown are copied aside | on |
| `VICTORY_CARD_ARENAS=1` | 64 KiB card-side page copies for memory read by address (ray tracing) | off; `run.sh` sets 1 |
| Textures | copied, tiled and converted where the host's layout differs; per texture | per texture |

Descriptor tables and the table of places that the CPU writes into write-combined VRAM are fenced before the card gets work (see [Records](#records-the-card-reads-the-titles-view-records)).

## The process heap

The runtime's own heap is mimalloc, placed above `um::SPACE` (`crates/victory-gpu/src/port_heap.rs`). Left alone, mimalloc takes memory wherever the OS gives it, which can be inside the title's address range; the title then crashed at load. Arenas of 8 GiB are reserved between 128 GiB and 1 TiB. Blocks over 1 GiB, or aligned over 64 KiB, get their own reservation in the same range. `VICTORY_PORT_HEAP=0` returns to the Windows heap.

## Switches

Defaults are the code's; `run.sh play` sets some of them, shown in the last column.

| Variable | Default | Effect | `run.sh play` |
|---|---|---|---|
| `VICTORY_UNIFIED` | on | `0`: no unified memory, copies for everything | |
| `VICTORY_UNIFIED_VRAM` | off | `1`: write-combined title memory may go to ReBAR VRAM | `1` |
| `VICTORY_UNIFIED_VRAM_MB` | unlimited | cap on VRAM pools, MiB | `1024` (`play.sh`: `10240`) |
| `VICTORY_LAZY` | on | `0`: map every page whole at the title's call | |
| `VICTORY_LAZY_CARD` | off | `1`: also hide pages from the card (broken) | |
| `VICTORY_MIRROR_ARENA` | off | make the lower mirror chunks first when one is needed | `1` |
| `VICTORY_ALIAS_RUNS` | off | map runs of pages in one driver call | `1` |
| `VICTORY_CARD_BUFFERS` | on | card copies of title buffers that are not read in place | |
| `VICTORY_UM_BIG_ON_CARD` | off | big buffers through card copies | |
| `VICTORY_GEOMETRY_COPIES` | off | vertex and index buffers through copies | |
| `VICTORY_CARD_SEND_HASHED` | off | send only changed pieces to card copies | |
| `VICTORY_RECORDS_UNSHOWN_TABLES` | on | copy aside descriptor tables the card is not shown | |
| `VICTORY_CARD_ARENAS` | off | card-side page copies for memory read by address | `1` |
| `VICTORY_CARD_ROOM_FOR_BUFFERS` | on | the texture queue keeps room on the card for card copies of title buffers not made yet | `0` |
| `VICTORY_UMA_WORKING_SET` | off | title buffers left in place after a card copy was refused no longer count against that room | `1` |
| `VICTORY_RECORDS` | on | `0`: host descriptor tables instead of the title's records (on only with unified memory) | |
| `VICTORY_RECORDS_CARD` | on | `0`: the table of places in an upload heap, not in a pool on the card | |
| `VICTORY_CARD_RAM_READS` | off | diagnostics: count bytes bound per frame by where the card reads them | |
| `VICTORY_PORT_HEAP` | on | `0`: Windows heap instead of mimalloc | |
| `VICTORY_PHYSICAL_TO_CARD` | off | `1`: a pool of physical pages first mapped write-combined moves to the card before first use | (`play.sh`: `1`) |
| `VICTORY_PHYSICAL_VRAM_MB` | unset | experiments: pools of physical pages of n MiB or more made on the card | |
| `VICTORY_PHYSICAL_CENSUS` | off | diagnostics: where the title maps each physical page, every 10 s | |
| `RADV_LAZY_L2_WRITEBACK` | on | `0`: write back L2 at every barrier | `1` |

## Limits

- **AMD only.** Everything above depends on `patches/mesa.patch`.
- **Resizable BAR** is needed for VRAM pools. Without it the runtime warns once and keeps title memory in RAM, where the card reads it over PCIe.
- **PCIe.** Pools in RAM are read by the card over PCIe on every access. On the reference box (PCIe 3.0 x16) an RGP capture of a frame in the open world, with the write-combined pool of physical pages on the card (`VICTORY_PHYSICAL_TO_CARD=1`), still shows 190-200 MB of PCIe traffic a frame, the same as before the move. About three quarters of it comes in bursts at the link's limit, while mesh-shader passes and compute dispatches run; copies account for under a tenth. The card waits on the link for 14-16 ms of a ~36 ms frame. [inference] The bytes are shader reads of title memory in RAM: buffers bound in place and, through records, reads by address, which the runtime's counters (`VICTORY_CARD_RAM_READS`) do not see. The move saved 1.8 ms a frame. Details: [pcie-traffic-rgp.md](pcie-traffic-rgp.md).
- **Missing pages.** A shader that reads a page with nothing bound reads zeros, and its stores there are lost.
- **4 KiB driver pages.** The alias interface installs 4 KiB pages, so the card's view of a partly mapped 64 KiB console page is per 4 KiB.
