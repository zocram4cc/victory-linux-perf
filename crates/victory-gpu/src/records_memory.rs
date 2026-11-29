//! Records' memory: the title view heaps' records, the regions of title
//! memory and the tables shaders read records through, as the card reads
//! them (coasting's `VICTORY_RECORDS`; plan notes/records-port-b2.md).
//!
//! Coasting keeps these in its unified memory. Here they are the same bytes
//! in memory the card reads in place: a title view heap is private memory of
//! ours opened as a heap ([`title_heap_memory`]), or a stretch of title
//! memory the port holds ([`title_heap_placed`]); a region is one placed
//! buffer over its heap ([`regions`]); the page directory and the row table
//! are upload memory that the CPU writes and the card reads.
//!
//! [`make_views`] makes the views in the host's heap, and [`covered`] and
//! [`heap_view`] answer for what it last made: the card reads the directory
//! and the views together, so they must agree.
//!
//! A title view heap let go by its token ([`TitleHeapMemory`]) keeps its
//! memory until [`make_views`] has nulled its slot in the host's heap: the
//! host's slot holds the buffer until then, and pages freed under a buffer the
//! card may still read lose the device.

use std::arch::x86_64::_mm_sfence;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};

use victory_shader::emit::{RECORDS_ENTRIES, RECORDS_HEAPS, RECORDS_PAGES, RECORDS_REGION_MOST, RECORDS_REGIONS, RECORDS_ROWS, RECORDS_SHAPES};
use windows::Win32::Graphics::Direct3D12::{ID3D12Device, ID3D12Heap, ID3D12Resource};
use windows::core::Interface;
use windows_sys::Win32::System::Memory as mem;

use crate::descriptor::host::HostHeap;
use crate::inplace::{Placed, place, place_part};
use crate::port;

/// The unit regions, heaps and the directory are cut on.
const K64: u64 = 64 << 10;
/// The first 4 GiB: all the directory names.
const LOW: u64 = 1 << 32;
/// Pages of the first 4 GiB: one directory entry each.
const PAGES: usize = (LOW / K64) as usize;
/// Rows of the table: one per entry, then one per shape.
const ROWS: usize = (RECORDS_ENTRIES + RECORDS_SHAPES) as usize;
/// Bytes of a row: `[offset low, offset high, length, word 3]`.
const ROW: usize = 16;
/// The records' title view heap slots.
const HEAPS: usize = RECORDS_HEAPS as usize;

/// What [`make_views`] returns when it could not make the views. No generation
/// is 0 ([`GENERATION`] starts at 1), so the caller's stamp then differs from
/// [`views_changed`] and the caller asks again.
const NOT_MADE: u64 = 0;

/// After a failed attempt the next one waits this long. The caller asks at
/// every bind, so a table that cannot get memory would otherwise be tried, and
/// logged, at each of them.
const RETRY_MS: u64 = 1000;

macro_rules! once {
    ($($arg:tt)*) => {{
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| tracing::warn!($($arg)*));
    }};
}

/// Whether records are on. The host sets the records' slots, and so
/// [`victory_shader::emit::records`], only when `VICTORY_RECORDS=1` turns them
/// on; with them off nothing here allocates or writes.
pub(crate) fn on() -> bool {
    victory_shader::emit::records() != 0
}

/// Counts every change the views depend on: a title view heap came or went, a
/// region opened or was forgotten. [`make_views`] returns the count it made the
/// views for; the caller makes them again once this has moved on from it.
/// Starts at 1, so [`NOT_MADE`] is never the current count.
static GENERATION: AtomicU64 = AtomicU64::new(1);

/// The host's milliseconds before which [`make_views`] does not try again.
static RETRY_AT: AtomicU64 = AtomicU64::new(0);

/// The views' generation (see [`make_views`]).
pub(crate) fn views_changed() -> u64 {
    GENERATION.load(Ordering::Acquire)
}

/// A region of title memory the card reads and writes in place: one placed
/// buffer over all of its heap, whose first byte is the region's `start`.
#[derive(Clone)]
pub(crate) struct RegionBuffer {
    pub(crate) start: u64,
    pub(crate) end: u64,
    pub(crate) buffer: ID3D12Resource,
    /// The buffer's heap, held with it: the title's memory is pinned while the
    /// heap stands, and must not be let go before the views are.
    _heap: ID3D12Heap,
}

/// A `VirtualAlloc` block, freed on drop. A heap opened on its pages holds
/// them while it stands, so a block that cannot be freed yet waits in
/// [`PENDING`] for a later call.
struct Allocation(usize);

impl Drop for Allocation {
    fn drop(&mut self) {
        if !release(self.0) {
            PENDING.lock().unwrap_or_else(|e| e.into_inner()).push(self.0);
            once!("a title view heap's pages are still held by its heap: freed once they are let go");
        }
    }
}

/// Blocks whose pages the heap still held when they were let go.
static PENDING: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// Frees the block at `base`; whether it is freed.
fn release(base: usize) -> bool {
    // SAFETY: a block of ours from `VirtualAlloc`, given back once.
    victory_core::mapping::changing(|| unsafe { mem::VirtualFree(base as *mut c_void, 0, mem::MEM_RELEASE) }) != 0
}

fn free_pending() {
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).retain(|&base| !release(base));
}

/// A title view heap of ours: its buffer and heap, and the block they are on.
/// Dropped in this order (declaration order), so the heap lets go first.
struct Own {
    buffer: ID3D12Resource,
    _heap: ID3D12Heap,
    _memory: Allocation,
}

/// A title view heap whose records the card reads.
struct HeapView {
    /// Unique over the run: [`TitleHeapMemory`] names its entry by it.
    id: u64,
    start: u64,
    len: u64,
    /// Our memory, whose buffer is the view; `None`: a stretch of title memory
    /// the port holds, read through the region that holds it.
    own: Option<Own>,
    /// Whether its view is in the host's heap, as [`make_views`] last made it.
    made: bool,
    /// Let go by its token. The slot stays taken, and the memory stays, until
    /// [`make_views`] has nulled the slot in the host's heap ([`free_gone`]).
    gone: bool,
}

/// What the views are made from, changed only under [`STATE`] (with
/// [`GENERATION`] moved by the change).
struct State {
    /// The first of the records' reserved slots the views were made at.
    first: u32,
    /// The regions the views name, `(start, end)`, as [`make_views`] committed.
    spans: Vec<(u64, u64)>,
    /// The port's regions the synced [`State::regions`] were made from:
    /// `(start, end, offset, heap)`.
    source: Vec<(u64, u64, u64, usize)>,
    /// The port's regions, synced: region `r` is entry `r`.
    regions: Vec<RegionBuffer>,
    /// Title view heap `h` (its record view is slot `first + h`).
    heaps: [Option<HeapView>; HEAPS],
}

// SAFETY: D3D12 objects are free-threaded, and every access is under the lock.
unsafe impl Send for State {}

static STATE: Mutex<State> = Mutex::new(State {
    first: 0,
    spans: Vec::new(),
    source: Vec::new(),
    regions: Vec::new(),
    heaps: [const { None }; HEAPS],
});

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Upload memory the CPU writes and the card reads, mapped for good.
struct Upload {
    buffer: ID3D12Resource,
    data: usize,
}

/// The page directory and the row table, made on first use.
struct Tables {
    directory: Option<Upload>,
    rows: Option<Upload>,
}

// SAFETY: as for [`State`].
unsafe impl Send for Tables {}

static TABLES: Mutex<Tables> = Mutex::new(Tables { directory: None, rows: None });

/// The row table's mapping, for [`row`] (0 until the table is made).
static ROWS_DATA: AtomicUsize = AtomicUsize::new(0);

/// `bytes` of upload memory, zeroed.
fn upload(bytes: u64) -> Option<Upload> {
    let (buffer, data) = crate::host::host()?.upload_buffer(bytes)?;
    // SAFETY: the mapping holds `bytes` of the buffer, for as long as it lives,
    // and the buffer is kept for good.
    unsafe { std::ptr::write_bytes(data, 0, bytes as usize) };
    Some(Upload { buffer, data: data as usize })
}

fn directory_of(tables: &mut Tables) -> Option<&Upload> {
    if tables.directory.is_none() {
        tables.directory = Some(upload((PAGES * 4) as u64)?);
    }
    tables.directory.as_ref()
}

fn rows_of(tables: &mut Tables) -> Option<&Upload> {
    if tables.rows.is_none() {
        let rows = upload((ROWS * ROW) as u64)?;
        ROWS_DATA.store(rows.data, Ordering::Release);
        tables.rows = Some(rows);
    }
    tables.rows.as_ref()
}

/// Whether the port's region `[start, end)` can be named by the directory:
/// whole 64 KiB pages, below 4 GiB.
fn fits(start: u64, end: u64) -> bool {
    start < end && end <= LOW && start.is_multiple_of(K64) && end.is_multiple_of(K64)
}

/// The region that answers page `page`: one that covers all of it, the one
/// reaching furthest (it covers the most of what starts in the page), the
/// lowest number on a tie. The directory and [`covered_in`] both use it, so
/// they cannot disagree.
fn owner(spans: &[(u64, u64)], page: u64) -> Option<usize> {
    let (start, end) = (page * K64, (page + 1) * K64);
    let mut best: Option<usize> = None;
    for (r, &(s, e)) in spans.iter().enumerate() {
        if s <= start && end <= e && best.is_none_or(|b| e > spans[b].1) {
            best = Some(r);
        }
    }
    best
}

/// Whether `[start, start + len)` lies in the region that answers its first
/// page: the address view reads only that one. An empty range is not read by
/// address.
fn covered_in(spans: &[(u64, u64)], start: u64, len: u64) -> bool {
    if len == 0 || start >= LOW {
        return false;
    }
    let Some(end) = start.checked_add(len) else {
        return false;
    };
    owner(spans, start / K64).is_some_and(|r| end <= spans[r].1)
}

/// The page directory for `spans`: per page below 4 GiB, `(r + 1) << 16 |
/// first page of region r` for the region [`owner`] names, 0 for none. The
/// shader's address view reads a page's region and offset from it.
fn directory(spans: &[(u64, u64)]) -> Vec<u32> {
    let mut out = vec![0u32; PAGES];
    for (r, &(start, end)) in spans.iter().enumerate() {
        let first = start / K64;
        for page in first..(end / K64).min(PAGES as u64) {
            if owner(spans, page) == Some(r) {
                out[page as usize] = ((r as u32 + 1) << 16) | first as u32;
            }
        }
    }
    out
}

/// Writes `row` at `index` of the table at `at`: four volatile dwords, so the
/// stores are not merged or dropped, then a fence for the card.
///
/// # Safety
/// Row `index` lies inside the table at `at`.
unsafe fn put_row(at: *mut u32, index: u32, row: [u32; 4]) {
    // SAFETY: the caller's: the row lies inside the table.
    unsafe {
        for (n, word) in row.into_iter().enumerate() {
            at.add(index as usize * 4 + n).write_volatile(word);
        }
        _mm_sfence();
    }
}

/// Writes row `index` of the row table: `[offset low, offset high, length,
/// word 3]`, the place of a record's view for the card (coasting's `row`).
/// Nothing while records are off.
pub(crate) fn row(index: u32, row: [u32; 4]) {
    if !on() || index as usize >= ROWS {
        return;
    }
    let mut at = ROWS_DATA.load(Ordering::Acquire);
    if at == 0 {
        let mut tables = TABLES.lock().unwrap_or_else(|e| e.into_inner());
        if rows_of(&mut tables).is_none() {
            return;
        }
        at = ROWS_DATA.load(Ordering::Acquire);
    }
    // SAFETY: `index` is inside the table, which is kept for good.
    unsafe { put_row(at as *mut u32, index, row) };
}

/// Brings the synced regions up to the port's: one placed buffer each, in the
/// port's order (which is the numbering). `None`: the generation moved while
/// they were placed, so nothing was kept and the caller makes nothing.
fn sync(device: &ID3D12Device, generation: u64) -> Option<()> {
    sync_held(device, &port::regions_snapshot(), generation)
}

/// [`sync`] for the regions `held`: the port's, or a test's.
fn sync_held(device: &ID3D12Device, held: &[port::Region], generation: u64) -> Option<()> {
    let source: Vec<(u64, u64, u64, usize)> = held.iter().map(|r| (r.start, r.end, r.offset, r.heap.as_raw() as usize)).collect();
    if state().source == source {
        return Some(());
    }
    let mut regions: Vec<RegionBuffer> = Vec::new();
    for region in held {
        if !fits(region.start, region.end) {
            once!("renderer port 1 region not whole 64 KiB pages below 4 GiB: not in the records' views");
            continue;
        }
        if regions.len() == RECORDS_REGION_MOST as usize {
            once!("more than {} regions of title memory: the rest are not in the records' views", RECORDS_REGION_MOST);
            break;
        }
        match place(device, &region.heap, region.offset, region.end - region.start) {
            Ok(buffer) => regions.push(RegionBuffer { start: region.start, end: region.end, buffer, _heap: region.heap.clone() }),
            Err(e) => tracing::warn!(start = format_args!("{:#x}", region.start), error = %e, "records: a region of title memory has no buffer; not in the records' views"),
        }
    }
    let mut state = state();
    if GENERATION.load(Ordering::Acquire) != generation {
        return None;
    }
    state.source = source;
    let old = std::mem::replace(&mut state.regions, regions);
    drop(state);
    for region in old {
        crate::host::retire(region);
    }
    Some(())
}

/// The regions the views name, synced, in order: region `r` is entry `r`.
pub(crate) fn regions() -> Vec<RegionBuffer> {
    state().regions.clone()
}

/// The port's regions changed (opened or forgotten). What the views name is
/// let go now, so records do not hold title memory the title has taken back
/// for longer than in-flight work needs it. Until [`make_views`] runs again,
/// [`covered`] says no and placed title heaps have no [`heap_view`].
pub(crate) fn regions_changed() {
    if !on() {
        return;
    }
    let stale = {
        let mut state = state();
        GENERATION.fetch_add(1, Ordering::Release);
        state.source.clear();
        state.spans.clear();
        for heap in state.heaps.iter_mut().flatten() {
            if heap.own.is_none() {
                heap.made = false;
            }
        }
        std::mem::take(&mut state.regions)
    };
    for region in stale {
        crate::host::retire(region);
    }
}

/// Whether `[start, start + len)` is read through the address view now: the
/// card reads it in the region the directory names for its first page.
pub(crate) fn covered(start: u64, len: u64) -> bool {
    covered_in(&state().spans, start, len)
}

/// The record view's slot of the title view heap at `start`, once
/// [`make_views`] has made it (the user word `USER_RECORDS` names it). `None`:
/// the heap has no view, so its draws take the path without records.
pub(crate) fn heap_view(start: u64) -> Option<u32> {
    let state = state();
    let h = state.heaps.iter().position(|heap| heap.as_ref().is_some_and(|heap| heap.start == start && heap.made && !heap.gone))?;
    Some(state.first + h as u32)
}

/// A title view heap whose records the card reads. Dropping the token lets the
/// heap's entry go ([`leave`]); its memory goes once [`make_views`] has let the
/// host's slot go too.
pub(crate) struct TitleHeapMemory {
    id: u64,
    /// The heap's first byte: the title's address for a placed heap, our block's
    /// for one of ours.
    pub(crate) start: u64,
}

impl Drop for TitleHeapMemory {
    fn drop(&mut self) {
        leave(self.id);
    }
}

/// `size` bytes of title view heap memory of ours (zeroed, a whole number of
/// 64 KiB pages), which the card reads as the heap's records. `None`: records
/// are off, the memory cannot be imported, or no record slot is left (the heap
/// then has records of its own only through the title's memory, which is what
/// it had before).
pub(crate) fn title_heap_memory(size: u64) -> Option<TitleHeapMemory> {
    if !on() {
        return None;
    }
    import(&crate::host::host()?.device, size)
}

/// Makes `size`'s worth of memory of ours into a title view heap: a block of
/// ours, a heap opened on it, and a buffer over all of it.
fn import(device: &ID3D12Device, size: u64) -> Option<TitleHeapMemory> {
    free_pending();
    let len = size.max(1).next_multiple_of(K64);
    // SAFETY: a new block of ours, committed and zeroed by the system.
    let base = victory_core::mapping::changing(|| unsafe { mem::VirtualAlloc(std::ptr::null(), len as usize, mem::MEM_RESERVE | mem::MEM_COMMIT, mem::PAGE_READWRITE) });
    if base.is_null() {
        tracing::warn!(len, "records: no memory for a title view heap; it has no records");
        return None;
    }
    // Freed on every way out of here until it is entered: a heap opened on it is
    // not made yet, so nothing reads it.
    let memory = Allocation(base as usize);
    let start = base as u64;
    let Placed { buffer, heap, .. } = match place_part(device, start, len) {
        Ok(placed) => placed,
        Err(why) => {
            tracing::warn!(len, error = ?why, "records: a title view heap is not imported; it has no records");
            return None;
        }
    };
    enter(start, len, Some(Own { buffer, _heap: heap, _memory: memory }))
}

/// The title view heap at `start`, `len` bytes, in the stretch of title memory
/// the port holds (opened now if none does): its record view is that stretch's
/// bytes. `None`: records are off, the port does not hold such memory (its
/// switch is off, or the memory is not one stretch of a section), or no record
/// slot is left.
pub(crate) fn title_heap_placed(start: u64, len: u64) -> Option<TitleHeapMemory> {
    if !on() {
        return None;
    }
    let host = crate::host::host()?;
    port::open_for(&host.device, start, len).ok()?;
    enter(start, len, None)
}

/// Enters a title view heap at the lowest slot free. A heap let go does not
/// free its slot until [`free_gone`]. `None`, and its memory goes, if all are
/// taken.
fn enter(start: u64, len: u64, own: Option<Own>) -> Option<TitleHeapMemory> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let mut state = state();
    let Some(h) = state.heaps.iter().position(Option::is_none) else {
        drop(state);
        once!("more than {} title view heaps: the rest have no records", RECORDS_HEAPS);
        return None;
    };
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    state.heaps[h] = Some(HeapView { id, start, len, own, made: false, gone: false });
    GENERATION.fetch_add(1, Ordering::Release);
    Some(TitleHeapMemory { id, start })
}

/// The token of heap `id` was dropped: its entry is let go ([`HeapView::gone`]).
fn leave(id: u64) {
    let mut state = state();
    if let Some(heap) = state.heaps.iter_mut().flatten().find(|heap| heap.id == id && !heap.gone) {
        heap.gone = true;
        GENERATION.fetch_add(1, Ordering::Release);
    }
}

/// A slot of the registry as [`make_views`] finds it.
enum Seen {
    Empty,
    /// Let go by its token: its view is nulled, and then its memory freed.
    Gone,
    /// Live: its id, its bytes, and its own buffer if it is ours.
    Live { id: u64, start: u64, len: u64, own: Option<ID3D12Resource> },
}

/// Every slot of the registry, as it is now.
fn seen() -> [Seen; HEAPS] {
    let state = state();
    std::array::from_fn(|h| match &state.heaps[h] {
        None => Seen::Empty,
        Some(heap) if heap.gone => Seen::Gone,
        Some(heap) => Seen::Live { id: heap.id, start: heap.start, len: heap.len, own: heap.own.as_ref().map(|own| own.buffer.clone()) },
    })
}

/// Takes the heaps let go in `slots` out of the registry, which frees their
/// slots, and returns their memory. [`make_views`] calls it once it has nulled
/// those slots in the host's heap; the caller retires what it gets, so the
/// memory goes after the work that may still read it.
fn free_gone(slots: &[usize]) -> Vec<Own> {
    let mut state = state();
    let mut owns = Vec::new();
    for &h in slots {
        if state.heaps[h].as_ref().is_some_and(|heap| heap.gone) {
            owns.extend(state.heaps[h].take().and_then(|heap| heap.own));
        }
    }
    owns
}

/// Points the view at `slot` of a placed title view heap (`start`, `len`) at
/// the region that answers its first page, if that region holds all of it at
/// a 16-byte offset (the raw view's rule). Whether it did.
fn placed_view(host: &HostHeap, slot: u32, regions: &[RegionBuffer], spans: &[(u64, u64)], start: u64, len: u64) -> bool {
    let Some(r) = owner(spans, start / K64).filter(|_| covered_in(spans, start, len)) else {
        host.null_raw_at(slot);
        return false;
    };
    let offset = start - regions[r].start;
    if !offset.is_multiple_of(16) {
        once!("a title view heap starts at an offset of its region that is not 16 bytes: it has no records");
        host.null_raw_at(slot);
        return false;
    }
    host.raw_at(slot, &regions[r].buffer, offset, len);
    true
}

/// Records a failed attempt at the views: the next one waits [`RETRY_MS`].
fn failed(why: &str) -> u64 {
    RETRY_AT.store(crate::host::now_ms() + RETRY_MS, Ordering::Relaxed);
    tracing::warn!(why, "records: the views are not made; asked again in a second");
    NOT_MADE
}

/// Makes the views in `host`'s heap at `first` (the records' reserved slots,
/// [`victory_shader::emit::records`]): each region's read and write views, each
/// title view heap's record view, the page directory and the row table. Makes
/// them from the port's regions as they are now. Returns the generation they
/// are made for: the caller stores it and asks again once [`views_changed`] has
/// moved on from it. [`NOT_MADE`] if they could not be made (the next try waits
/// [`RETRY_MS`]); the generation it started from if something changed meanwhile.
pub(crate) fn make_views(host: &HostHeap, first: u32) -> u64 {
    let generation = GENERATION.load(Ordering::Acquire);
    if !on() {
        return generation;
    }
    if crate::host::now_ms() < RETRY_AT.load(Ordering::Relaxed) {
        return NOT_MADE;
    }
    let Some(device) = crate::host::host().map(|card| card.device.clone()) else {
        return failed("no host device");
    };
    let (dir_buffer, dir_data, rows_buffer) = {
        let mut tables = TABLES.lock().unwrap_or_else(|e| e.into_inner());
        let Some((dir_buffer, dir_data)) = directory_of(&mut tables).map(|dir| (dir.buffer.clone(), dir.data)) else {
            return failed("no memory for the page directory");
        };
        let Some(rows_buffer) = rows_of(&mut tables).map(|rows| rows.buffer.clone()) else {
            return failed("no memory for the row table");
        };
        (dir_buffer, dir_data, rows_buffer)
    };
    if sync(&device, generation).is_none() {
        return generation;
    }
    let regions = regions();
    let spans: Vec<(u64, u64)> = regions.iter().map(|region| (region.start, region.end)).collect();
    for r in 0..RECORDS_REGION_MOST {
        let read = first + RECORDS_REGIONS + r;
        let write = read + RECORDS_REGION_MOST;
        match regions.get(r as usize) {
            Some(region) => {
                let len = region.end - region.start;
                host.raw_at(read, &region.buffer, 0, len);
                host.raw_uav_at(write, &region.buffer, 0, len);
            }
            None => {
                host.null_raw_at(read);
                host.null_raw_uav_at(write);
            }
        }
    }
    // Every slot as it is now. A heap let go has its slot nulled here, and its
    // memory is freed only after that (the host's slot holds its buffer).
    let mut made = Vec::new();
    let mut nulled = Vec::new();
    for (h, seen) in seen().into_iter().enumerate() {
        let slot = first + h as u32;
        match seen {
            Seen::Empty => host.null_raw_at(slot),
            Seen::Gone => {
                host.null_raw_at(slot);
                nulled.push(h);
            }
            Seen::Live { id, start, len, own } => {
                let view = match own {
                    Some(buffer) => {
                        host.raw_at(slot, &buffer, 0, len);
                        true
                    }
                    None => placed_view(host, slot, &regions, &spans, start, len),
                };
                if view {
                    made.push(id);
                }
            }
        }
    }
    // The directory names the regions the views above were made from.
    let entries = directory(&spans);
    // SAFETY: the mapping holds the directory's `PAGES` dwords and nothing else
    // writes them; the fence orders the stores before the card's reads.
    unsafe {
        std::ptr::copy_nonoverlapping(entries.as_ptr().cast::<u8>(), dir_data as *mut u8, PAGES * 4);
        _mm_sfence();
    }
    host.raw_at(first + RECORDS_PAGES, &dir_buffer, 0, (PAGES * 4) as u64);
    host.raw_at(first + RECORDS_ROWS, &rows_buffer, 0, (ROWS * ROW) as u64);
    let owns = free_gone(&nulled);
    {
        let mut state = state();
        // Kept only if nothing changed meanwhile; otherwise the caller asks again.
        if GENERATION.load(Ordering::Acquire) == generation {
            state.first = first;
            state.spans = spans;
            for heap in state.heaps.iter_mut().flatten() {
                heap.made = made.contains(&heap.id);
            }
        }
    }
    // Last, once nothing bound names them: the memory goes after the work that
    // may still read it.
    for own in owns {
        crate::host::retire(own);
    }
    tracing::info!(regions = regions.len(), "records: views made");
    free_pending();
    generation
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
    use windows::Win32::Graphics::Direct3D12::D3D12CreateDevice;

    /// The default adapter: the card, where the test runs on one.
    fn device() -> Option<ID3D12Device> {
        let mut device: Option<ID3D12Device> = None;
        // SAFETY: plain device creation on the default adapter.
        let made = unsafe { D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device) };
        device.filter(|_| made.is_ok())
    }

    /// The registry and the regions are statics: the tests that use them take
    /// turns, each from an empty set ([`reset`]).
    fn turn() -> MutexGuard<'static, ()> {
        static TURN: Mutex<()> = Mutex::new(());
        TURN.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Empties the registry and the regions.
    fn reset() {
        let mut state = state();
        state.heaps = [const { None }; HEAPS];
        state.regions.clear();
        state.source.clear();
        state.spans.clear();
        state.first = 0;
    }

    /// The length of the registry's entry for `token`.
    fn len_of(token: &TitleHeapMemory) -> u64 {
        let state = state();
        let heap = state.heaps.iter().flatten().find(|heap| heap.id == token.id).expect("the heap is entered");
        heap.len
    }

    /// The slot of the registry's entry at `start`, let go or not.
    fn slot_of(start: u64) -> Option<usize> {
        state().heaps.iter().position(|heap| heap.as_ref().is_some_and(|heap| heap.start == start))
    }

    /// The buffer of the title view heap entered at `start`, if it is ours.
    fn own_buffer(start: u64) -> Option<ID3D12Resource> {
        state().heaps.iter().flatten().find(|heap| heap.start == start).and_then(|heap| heap.own.as_ref()).map(|own| own.buffer.clone())
    }

    /// Whether the block at `at` is committed, not yet freed.
    fn committed(at: u64) -> bool {
        // SAFETY: plain data filled in by the query.
        let mut info: mem::MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a valid out pointer of the right size.
        unsafe { mem::VirtualQuery(at as *const c_void, &mut info, std::mem::size_of_val(&info)) };
        info.State == mem::MEM_COMMIT
    }

    /// A title view heap is the card's bytes at the title's address: what the
    /// CPU writes there the card reads, and what the card writes lands there.
    /// Let go by its token, its memory stays until make_views has nulled its
    /// slot and taken the entry; then it is freed.
    #[test]
    fn a_title_heap_is_the_cards_bytes_at_its_address() {
        let Some(device) = device() else {
            eprintln!("not tried: no device");
            return;
        };
        let _turn = turn();
        reset();
        let heap = import(&device, 3 * K64 + 100).expect("a title view heap is imported");
        let start = heap.start;
        let len = len_of(&heap);
        assert_eq!((start % K64, len), (0, 4 * K64));
        let pattern: Vec<u8> = (0..len).map(|i| (i as u8).wrapping_mul(7).wrapping_add(3)).collect();
        // SAFETY: the heap's memory, committed and ours until the heap goes.
        unsafe { std::ptr::copy_nonoverlapping(pattern.as_ptr(), start as *mut u8, pattern.len()) };
        let buffer = own_buffer(start).expect("the heap is entered");
        let mut rig = crate::inplace::Rig::new(&device).expect("a rig");
        assert!(rig.fetch(&buffer, 0, len as usize).expect("a read by the card") == pattern, "the card reads the title's bytes");
        rig.store(&buffer, 16, &[0xa5; 64]).expect("a write by the card");
        // SAFETY: as above; the card's write has finished (the rig waits for it).
        let back = unsafe { std::slice::from_raw_parts((start + 16) as *const u8, 64) };
        assert_eq!(back, [0xa5; 64], "the card's write is at the title's address");
        assert!(heap_view(start).is_none(), "no view before make_views");
        drop(buffer);
        drop(heap);
        assert!(committed(start), "let go by its token, the memory stays: the host's slot may still name its buffer");
        assert!(own_buffer(start).is_some(), "the entry stays until make_views takes it");
        let owns = free_gone(&[slot_of(start).expect("the entry is there")]);
        assert_eq!(owns.len(), 1, "the entry's memory is taken once its slot is nulled");
        drop(owns);
        let freed = (0..500).any(|_| {
            free_pending();
            let gone = !committed(start);
            if !gone {
                std::thread::sleep(Duration::from_millis(10));
            }
            gone
        });
        assert!(freed, "the block is freed once its view is let go");
    }

    /// A slot is taken again only once its heap's view is let go: a dropped
    /// token leaves its slot to [`free_gone`], which make_views calls after it
    /// has nulled the slot in the host's heap.
    #[test]
    fn a_title_heap_takes_a_free_record_slot_once_its_view_is_let_go() {
        let _turn = turn();
        reset();
        let at = |n: u64| 0x7_7000_0000 + n * K64;
        let a = enter(at(0), K64, None).expect("a slot");
        let b = enter(at(1), K64, None).expect("a slot");
        let sa = slot_of(at(0)).expect("entered");
        assert_ne!(slot_of(at(1)), Some(sa), "two heaps, two slots");
        drop(a);
        let c = enter(at(2), K64, None).expect("a slot");
        assert_ne!(slot_of(at(2)), Some(sa), "a slot the host may still name is not reused");
        assert!(free_gone(&[sa]).is_empty(), "no memory of its own to take");
        let d = enter(at(3), K64, None).expect("a slot");
        assert_eq!(slot_of(at(3)), Some(sa), "the slot let go is taken again");
        drop((b, c, d));
    }

    /// A region of title memory is one placed buffer over its whole heap: the
    /// card reads the bytes at the title's address, and what it writes lands
    /// there.
    #[test]
    fn a_region_is_one_buffer_over_its_heap() {
        let Some(device) = device() else {
            eprintln!("not tried: no device");
            return;
        };
        let _turn = turn();
        reset();
        let len = 4 * K64;
        // SAFETY: a block of the test's own, committed; freed at the end.
        let base = unsafe { mem::VirtualAlloc(std::ptr::null(), len as usize, mem::MEM_RESERVE | mem::MEM_COMMIT, mem::PAGE_READWRITE) } as u64;
        let block = Allocation(base as usize);
        let heap = crate::inplace::open(&device, crate::inplace::From::Part(base as usize, len as usize)).expect("a heap on the block");
        let region = port::Region { start: base, end: base + len, heap, offset: 0 };
        sync_held(&device, &[region], views_changed()).expect("the regions are synced");
        let regions = regions();
        let [region] = regions.as_slice() else {
            panic!("one region, one buffer");
        };
        assert_eq!((region.start, region.end), (base, base + len));
        let pattern: Vec<u8> = (0..len).map(|i| (i as u8).wrapping_mul(5).wrapping_add(9)).collect();
        // SAFETY: the block's memory, committed and ours.
        unsafe { std::ptr::copy_nonoverlapping(pattern.as_ptr(), base as *mut u8, pattern.len()) };
        let mut rig = crate::inplace::Rig::new(&device).expect("a rig");
        assert!(rig.fetch(&region.buffer, 0, len as usize).expect("a read by the card") == pattern, "the card reads the region's bytes");
        rig.store(&region.buffer, K64 + 16, &[0x5a; 64]).expect("a write by the card");
        // SAFETY: as above; the card's write has finished (the rig waits for it).
        let back = unsafe { std::slice::from_raw_parts((base + K64 + 16) as *const u8, 64) };
        assert_eq!(back, [0x5a; 64], "the card's write is at the title's address");
        drop(regions);
        reset();
        drop(block);
    }

    /// The stamp of a failed [`make_views`] ([`NOT_MADE`]) is never the current
    /// one: no generation is 0, so the caller asks again.
    #[test]
    fn the_views_stamp_is_never_the_not_made_one() {
        assert_ne!(views_changed(), NOT_MADE);
    }

    /// Covered means the whole range lies in the one region that answers its
    /// first page: exact at the edges of each region, and where regions overlap.
    #[test]
    fn covered_is_exact_at_the_edges_of_the_regions() {
        let spans = [(0x1_0000, 0x3_0000)];
        assert!(covered_in(&spans, 0x1_0000, 0x2_0000), "the whole region");
        assert!(covered_in(&spans, 0x2_ffff, 1), "its last byte");
        assert!(!covered_in(&spans, 0x2_ffff, 2), "one byte past its end");
        assert!(!covered_in(&spans, 0x3_0000, 1), "the byte after it");
        assert!(!covered_in(&spans, 0xffff, 1), "the byte before it");
        assert!(!covered_in(&spans, 0x1_0000, 0), "nothing to read");
        assert!(!covered_in(&spans, u64::MAX - 1, 4), "wraps around");
        assert!(!covered_in(&spans, LOW, 1), "above the first 4 GiB");
        let spans = [(0x1_0000, 0x2_0000), (0x1_0000, 0x4_0000)];
        assert!(covered_in(&spans, 0x1_8000, 0x2_0000), "the region reaching furthest answers the page");
        assert!(!covered_in(&spans, 0x3_ffff, 2), "past the furthest region's end");
    }

    /// The directory names, per page, the region that answers it: `(r + 1) <<
    /// 16 | first page`, 0 for a page in none; where regions overlap, the one
    /// reaching furthest, and the lowest number on a tie.
    #[test]
    fn the_page_directory_names_the_region_that_answers_each_page() {
        let dir = directory(&[(0x1_0000, 0x3_0000)]);
        assert_eq!(dir.len(), PAGES);
        assert_eq!([dir[0], dir[1], dir[2], dir[3]], [0, 0x1_0001, 0x1_0001, 0]);
        let dir = directory(&[(0x1_0000, 0x2_0000), (0x1_0000, 0x4_0000)]);
        assert_eq!([dir[1], dir[2], dir[3]], [0x2_0001, 0x2_0001, 0x2_0001], "the furthest end answers");
        let dir = directory(&[(0x2_0000, 0x3_0000), (0x2_0000, 0x3_0000)]);
        assert_eq!(dir[2], 0x1_0002, "the lowest number on a tie");
        assert!(directory(&[]).iter().all(|&entry| entry == 0), "no regions, no entries");
    }

    /// The directory cuts regions on 64 KiB pages: a region that is not whole
    /// pages, or that lies above the first 4 GiB, is not named.
    #[test]
    fn only_whole_pages_below_4_gib_are_named() {
        assert!(fits(0x1_0000, 0x2_0000));
        assert!(!fits(0x1_0010, 0x2_0000), "a start off the page");
        assert!(!fits(0x1_0000, 0x2_0010), "an end off the page");
        assert!(!fits(0x2_0000, 0x2_0000), "empty");
        assert!(!fits(LOW - K64, LOW + K64), "above the first 4 GiB");
    }

    /// A row is its four words at its index, and nothing else is written.
    #[test]
    fn a_row_is_four_words_at_its_index() {
        let mut table = vec![0u32; 4 * 8];
        // SAFETY: row 5 is inside the table.
        unsafe { put_row(table.as_mut_ptr(), 5, [1, 2, 3, 4]) };
        assert_eq!(&table[20..24], &[1, 2, 3, 4]);
        assert!(table[..20].iter().chain(&table[24..]).all(|&word| word == 0));
    }
}
