//! Records: the card finds the views of a title's descriptor tables itself,
//! from the title's own descriptor records, instead of the host making a
//! table for every draw. Coasting's `VICTORY_RECORDS`, ported without its UM
//! and copy-aside paths; on with `VICTORY_RECORDS=1` and the host's room for
//! them ([`on`]).
//!
//! A title view heap slot holds `[VIEW_TAG, w1, w2, w3]` (`descriptor.rs`,
//! `record`): words 1 and 2 name the view, word 3 holds [`RECORD_BUFFER`],
//! [`RECORD_UNCOVERED`] and the view's canonical slot ([`RECORD_SLOTS`]).
//! Each distinct view a record names has one canonical slot while it is
//! named, shown in the canonical heap ([`heap`]) that every draw binds.
//! Rows of entries and shapes for the card's address views go through
//! `records_memory::row`.

use std::collections::HashMap;
use std::sync::atomic::{
    AtomicU32, AtomicU64,
    Ordering::{AcqRel, Acquire, Relaxed, Release},
};
use std::sync::{LazyLock, Mutex};

use victory_shader::emit::{RECORD_BUFFER, RECORD_SLOTS, RECORD_UNCOVERED, RECORDS_ENTRIES, RECORDS_SHAPES};
use windows::Win32::Graphics::Direct3D12::D3D12_SRV_DIMENSION_RAYTRACING_ACCELERATION_STRUCTURE;

use crate::descriptor::host::{self, HostHeap};
use crate::descriptor::{Heap, VIEW_TAG, View, canon_heap, put_record_view, title_view_heaps, view_at};
use crate::object::This;

/// Canonical slots (slot 0 is none).
const SLOTS: u32 = 1 << 20;
/// Rows of the table of the views' places: one per entry, one per shape.
const ROWS: usize = (RECORDS_ENTRIES + RECORDS_SHAPES) as usize;
const SHARDS: usize = 64;
/// Title slots [`round`] looks at in each required round, so each is told
/// within a few rounds even when no page says it changed.
const AUDIT: u32 = 8192;
/// A slot idle for this many rests is freed when the canon is crowded
/// ([`Canon::long`]).
const LONG: u32 = 64;
/// Set in a slot's refcount while it is freed.
const BUSY: u32 = 1 << 30;

type Shard = Mutex<HashMap<u64, u32, std::hash::BuildHasherDefault<crate::host::AddressHash>>>;

/// Counters, summed since the last frame line ([`line`]).
const MADE: usize = 0;
const FREED: usize = 1;
const TOLD: usize = 2;
const MOVED: usize = 3;
const STALE: usize = 4;
pub(crate) const SCANNED: usize = 5;
pub(crate) const SLOW: usize = 6;
pub(crate) const FRESH: usize = 7;
pub(crate) const WRITTEN: usize = 8;
pub(crate) const AGAIN: usize = 9;
pub(crate) const FIRST: usize = 10;
const STOOD: usize = 11;
const FULL: usize = 12;
pub(crate) const UNPLANNED: usize = 13;
const APART: usize = 14;
const UNMADE: usize = 15;
const RESTED: usize = 16;
static STATS: [AtomicU64; 17] = [const { AtomicU64::new(0) }; 17];

/// The step ageing slots: one a required round ([`round`]).
static STEP: AtomicU32 = AtomicU32::new(1);
/// The age a slot must reach to be put to rest ([`round`] sets it);
/// `u32::MAX` until the first round.
static REST: AtomicU32 = AtomicU32::new(u32::MAX);

/// The canonical heap, for the life of the process: the title heaps' mirrors
/// and the card's bindings reach it by address. `None` if it could not be made.
static CANON_HEAP: LazyLock<Option<CanonHeap>> = LazyLock::new(|| canon_heap(SLOTS).map(CanonHeap));

/// The canonical heap, shared by address as the title heaps are: the threads
/// that make and read its records reach it through its atomics and locks, and
/// the rest is set once.
struct CanonHeap(Box<Heap>);

// SAFETY: see [`CanonHeap`]: what changes in the heap is atomic or under a
// lock, and its memory is written only through the canon.
unsafe impl Send for CanonHeap {}
unsafe impl Sync for CanonHeap {}

/// Whether the switch is set (`VICTORY_RECORDS=1`; off by default).
pub(crate) fn wanted() -> bool {
    static WANTED: LazyLock<bool> = LazyLock::new(|| std::env::var_os("VICTORY_RECORDS").is_some_and(|v| v == "1"));
    *WANTED
}

/// Whether records are on: the switch is set and the host made room for
/// their views (`victory_shader::emit::set_records`, from `probe_view_limit`).
pub(crate) fn on() -> bool {
    wanted() && victory_shader::emit::records() != 0
}

/// The canonical heap ([`CANON_HEAP`]); `None` while records are off.
pub(crate) fn heap() -> Option<&'static Heap> {
    if !on() {
        return None;
    }
    CANON_HEAP.as_ref().map(|h| &*h.0)
}

fn step() -> u32 {
    STEP.load(Relaxed)
}

pub(crate) fn count(what: usize, n: u64) {
    STATS[what].fetch_add(n, Relaxed);
}

/// The record key of a view: words 1 and 2 of the record that names it.
fn key_of(i: u32, generation: u32) -> u64 {
    u64::from(generation) << 32 | u64::from(i)
}

fn shard_of(key: u64) -> usize {
    (key.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 58) as usize % SHARDS
}

fn read(handle: u64) -> [u32; 4] {
    // SAFETY: the handle is a 32-byte descriptor slot the title passes back.
    unsafe { (handle as *const [u32; 4]).read_volatile() }
}

/// What the canon asks of the host view heap its slots are shown in:
/// [`HostHeap`], and a stand-in in tests, so the canon's logic runs without
/// a device.
pub(crate) trait HostSlots: 'static {
    /// Shows the record at `handle` in host slot `slot` (`for_draw`: as a
    /// draw reads it, which makes a buffer view's host copy).
    fn mirror(&self, slot: u32, handle: u64, for_draw: bool);
    /// Whether host slot `slot` is null (put to rest).
    fn rests(&self, slot: u32) -> bool;
    /// Makes host slot `slot` null, keeping the view named.
    fn rest(&self, slot: u32);
    /// The record key host slot `slot` shows (0: none).
    fn quick_key(&self, slot: u32) -> u64;
    /// Shows slot `from`'s view in slot `to` while the new one is made
    /// (`true` if it did).
    fn stand_in(&self, to: u32, from: u32) -> bool;
    /// A title slot names the texture view canonical slot `slot`'s record at
    /// `handle` holds: the slot goes to the texture pass's queue (and waits for
    /// its texture's host copy), without being made null.
    fn told(&self, slot: u32, handle: u64);
}

impl HostSlots for HostHeap {
    fn mirror(&self, slot: u32, handle: u64, for_draw: bool) {
        HostHeap::mirror(self, slot, handle, for_draw);
    }

    fn rests(&self, slot: u32) -> bool {
        HostHeap::rests(self, slot)
    }

    fn rest(&self, slot: u32) {
        HostHeap::rest(self, slot);
    }

    fn quick_key(&self, slot: u32) -> u64 {
        HostHeap::quick_key(self, slot)
    }

    fn stand_in(&self, to: u32, from: u32) -> bool {
        HostHeap::stand_in(self, to, from)
    }

    fn told(&self, slot: u32, handle: u64) {
        HostHeap::texture_slot_told(self, slot, handle);
    }
}

/// The canonical slots. Each distinct view named by a record has one while it
/// is named, shown in host slot of the same number. A slot's refcount counts
/// the title slots naming it.
pub(crate) struct Canon<H: HostSlots = HostHeap> {
    pub(crate) host: &'static H,
    /// The canonical records: slot `c` is at `start + 32 c`.
    start: u64,
    slots: u32,
    /// The record key of each slot (0: free).
    keys: Box<[AtomicU64]>,
    refs: Box<[AtomicU32]>,
    /// The step each slot was last named or touched at (its age).
    named: Box<[AtomicU32]>,
    shards: Box<[Shard]>,
    /// Slots given back, reused first.
    free: Mutex<Vec<u32>>,
    next: AtomicU32,
    /// Where [`Canon::reclaim`] looks next.
    cursor: AtomicU32,
}

// SAFETY: the host and the records are shared for the life of the canon,
// which reaches them only through atomics and locks.
unsafe impl<H: HostSlots> Send for Canon<H> {}
unsafe impl<H: HostSlots> Sync for Canon<H> {}

impl<H: HostSlots> Canon<H> {
    fn with(host: &'static H, start: u64, slots: u32) -> Self {
        let cells = |n: u32| (0..n).map(|_| AtomicU32::new(0)).collect::<Box<[_]>>();
        Canon {
            host,
            start,
            slots,
            keys: (0..slots).map(|_| AtomicU64::new(0)).collect(),
            refs: cells(slots),
            named: cells(slots),
            shards: (0..SHARDS).map(|_| Shard::default()).collect(),
            free: Mutex::new(Vec::new()),
            next: AtomicU32::new(1),
            cursor: AtomicU32::new(1),
        }
    }

    pub(crate) fn handle(&self, slot: u32) -> u64 {
        self.start + u64::from(slot) * 32
    }

    pub(crate) fn holds(&self, slot: u32, key: u64) -> bool {
        slot != 0 && self.keys.get(slot as usize).is_some_and(|k| k.load(Acquire) == key)
    }

    pub(crate) fn touch(&self, slot: u32) {
        let now = step();
        if let Some(named) = self.named.get(slot as usize)
            && named.load(Relaxed) != now
        {
            named.store(now, Relaxed);
        }
    }

    fn take(&self) -> u32 {
        if let Some(slot) = self.free.lock().unwrap_or_else(|e| e.into_inner()).pop() {
            return slot;
        }
        let slot = self.next.fetch_add(1, AcqRel);
        if slot < self.slots {
            return slot;
        }
        self.next.store(self.slots, Release);
        0
    }

    /// The canonical slot of view `key`, made if it has none. `now`: the
    /// view is shown in its host slot at once (a buffer view a draw reads);
    /// else its host slot waits for a draw or a texture pass.
    pub(crate) fn slot(&self, key: u64, now: bool) -> u32 {
        let frame = step();
        let shard = &self.shards[shard_of(key)];
        let slot = {
            let mut map = shard.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(&slot) = map.get(&key) {
                self.named[slot as usize].store(frame, Relaxed);
                return slot;
            }
            let mut slot = self.take();
            if slot == 0 {
                drop(map);
                let rest = REST.load(Relaxed);
                self.reclaim(self.slots, rest, rest);
                map = shard.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(&slot) = map.get(&key) {
                    return slot;
                }
                slot = self.take();
                if slot == 0 {
                    if STATS[FULL].fetch_add(1, Relaxed) == 0 {
                        tracing::error!("records: every view slot is held; new views read nothing");
                    }
                    return 0;
                }
            }
            self.named[slot as usize].store(frame, Relaxed);
            self.keys[slot as usize].store(key, Release);
            // Read by nothing but this canon: the view's key, no slot.
            let words = [VIEW_TAG, key as u32, (key >> 32) as u32, 0];
            // SAFETY: a slot of the canonical records, written under its shard's lock.
            unsafe { (self.handle(slot) as *mut [u32; 4]).write_volatile(words) };
            map.insert(key, slot);
            slot
        };
        STATS[MADE].fetch_add(1, Relaxed);
        if now {
            self.host.mirror(slot, self.handle(slot), true);
        }
        slot
    }

    fn hold(&self, slot: u32, key: u64) -> bool {
        let Some(refs) = self.refs.get(slot as usize) else {
            return false;
        };
        if refs.fetch_add(1, AcqRel) < BUSY && self.keys[slot as usize].load(Acquire) == key {
            return true;
        }
        refs.fetch_sub(1, AcqRel);
        false
    }

    fn release(&self, slot: u32) {
        if let Some(refs) = self.refs.get(slot as usize) {
            self.named[slot as usize].store(step(), Relaxed);
            refs.fetch_sub(1, AcqRel);
        }
    }

    /// Ends the claim [`Canon::reclaim`] made on a slot it frees. The count is
    /// BUSY, plus any [`Canon::hold`] that read it before the claim ended, and
    /// those take themselves back: subtracting BUSY keeps their count, where
    /// storing 0 would let their undo wrap it to `u32::MAX`.
    fn unclaim(&self, slot: u32) {
        self.refs[slot as usize].fetch_sub(BUSY, Release);
    }

    /// Puts to rest the slots that are unheld and idle for `rest` steps (at
    /// most `most` of them, from the cursor on), and frees them once idle for
    /// `long` steps.
    fn reclaim(&self, most: u32, rest: u32, long: u32) {
        let end = self.next.load(Acquire).min(self.slots);
        if end <= 1 || rest == u32::MAX {
            return;
        }
        let aged = |slot: u32| step().saturating_sub(self.named[slot as usize].load(Relaxed));
        for _ in 0..most.min(end - 1) {
            let mut slot = self.cursor.fetch_add(1, Relaxed);
            if slot >= end {
                self.cursor.store(2, Relaxed);
                slot = 1;
            }
            let key = self.keys[slot as usize].load(Acquire);
            if key == 0 || self.refs[slot as usize].load(Acquire) != 0 || aged(slot) < rest {
                continue;
            }
            if aged(slot) < long {
                if self.host.rests(slot) {
                    continue;
                }
                if let Some(view) = view_at(key as u32, (key >> 32) as u32) {
                    self.host.rest(slot);
                    STATS[RESTED].fetch_add(1, Relaxed);
                    // Held again meanwhile: a buffer's view is made again now; a
                    // texture's slot goes back to the texture pass (as in `told_at`).
                    if self.refs[slot as usize].load(Acquire) != 0 || aged(slot) < rest {
                        if matches!(kind(&view), Kind::Buffer) {
                            self.host.mirror(slot, self.handle(slot), true);
                        } else {
                            self.host.told(slot, self.handle(slot));
                        }
                    }
                    continue;
                }
            }
            {
                let mut map = self.shards[shard_of(key)].lock().unwrap_or_else(|e| e.into_inner());
                if aged(slot) < rest || self.refs[slot as usize].compare_exchange(0, BUSY, AcqRel, Acquire).is_err() {
                    continue;
                }
                map.remove(&key);
                self.keys[slot as usize].store(0, Release);
                // SAFETY: as in `slot`: a canonical record, under its shard's lock.
                unsafe { (self.handle(slot) as *mut [u32; 4]).write_volatile([0; 4]) };
            }
            self.host.mirror(slot, self.handle(slot), false);
            self.unclaim(slot);
            self.free.lock().unwrap_or_else(|e| e.into_inner()).push(slot);
            STATS[FREED].fetch_add(1, Relaxed);
        }
    }

    /// The age from which [`Canon::reclaim`] frees rather than rests: `rest`
    /// times [`LONG`] while the canon is crowded, else never.
    fn long(&self, rest: u32) -> u32 {
        let crowded = self.next.load(Relaxed) > self.slots / 2
            && self.free.lock().unwrap_or_else(|e| e.into_inner()).len() < (self.slots / 16) as usize;
        if crowded { rest.saturating_mul(LONG) } else { u32::MAX }
    }

    /// The canonical slot of the view that record `words` names, repairing
    /// word 3 at `handle` when it names another slot.
    pub(crate) fn resolve(&self, handle: u64, words: &[u32; 4]) -> u32 {
        let key = key_of(words[1], words[2]);
        let named = words[3] & RECORD_SLOTS;
        if self.holds(named, key) {
            return named;
        }
        STATS[STALE].fetch_add(1, Relaxed);
        let slot = match view_at(words[1], words[2]) {
            Some(view) if !matches!(kind(&view), Kind::Other) => self.slot(key, words[3] & RECORD_BUFFER != 0),
            _ => 0,
        };
        if slot != named {
            put_record_view(handle, words[3] & !RECORD_SLOTS | slot);
        }
        slot
    }
}

/// The canonical slots, made on first use: `None` while records are off or
/// the canonical heap could not be made.
pub(crate) fn canon() -> Option<&'static Canon> {
    static CANON: LazyLock<Option<Canon>> = LazyLock::new(|| {
        let heap = heap()?;
        let host = heap.host()?;
        tracing::info!(slots = SLOTS, first = victory_shader::emit::records(), "records: the card reads the title's view records and its memory by address");
        Some(Canon::with(host, heap.start, SLOTS))
    });
    if !on() {
        return None;
    }
    CANON.as_ref()
}

/// What a view is, to the records.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A buffer the card reads by address or through a slot.
    Buffer,
    /// A ray-tracing structure: the card walks it from its address.
    Structure,
    Texture,
    /// A sampler: no record names one.
    Other,
}

fn kind(view: &View) -> Kind {
    const STRUCTURE: u32 = D3D12_SRV_DIMENSION_RAYTRACING_ACCELERATION_STRUCTURE.0 as u32;
    let object = |r: &usize| crate::resource::buffer_bytes(*r as This).is_some();
    match view {
        View::Constant(..) => Kind::Buffer,
        View::Placed(_, resource, _) if resource[0] == 1 => Kind::Buffer,
        View::Placed(..) => Kind::Texture,
        View::Shader(_, Some(desc)) if desc[1] == STRUCTURE => Kind::Structure,
        View::Shader(r, _) | View::Unordered(r, _, _) if object(r) => Kind::Buffer,
        View::Shader(..) | View::Unordered(..) => Kind::Texture,
        View::Sampler(_) | View::ConsoleSampler(_) => Kind::Other,
    }
}

fn typed(view: &View) -> bool {
    matches!(host::view_elements(view), Some((0, false, _)))
}

/// The title memory a view reads: its start and length (`None`: no memory).
fn range(view: &View) -> Option<(u64, u64)> {
    match view {
        View::Constant(address, size) => Some((*address, u64::from(*size))),
        View::Shader(r, None) | View::Unordered(r, _, None) => {
            let (data, len) = crate::resource::buffer_bytes(*r as This)?;
            Some((data as u64, len))
        }
        _ => host::buffer_range(view),
    }
}

/// The bits of word 3 that a view's kind and memory give, without its slot:
/// [`RECORD_BUFFER`] for a buffer or a structure, and [`RECORD_UNCOVERED`] for
/// a buffer whose memory `covered` does not hold (memory the card cannot read
/// in place, which shaders read through its slot).
fn bits(view: &View, k: Kind, covered: impl Fn(u64, u64) -> bool) -> u32 {
    match k {
        Kind::Buffer => match range(view) {
            Some((start, bytes)) if start != 0 && bytes != 0 && !covered(start, bytes) => RECORD_BUFFER | RECORD_UNCOVERED,
            _ => RECORD_BUFFER,
        },
        Kind::Structure => RECORD_BUFFER,
        Kind::Texture | Kind::Other => 0,
    }
}

/// Word 3 of the record of view `(i, generation)`: [`bits`] and the view's
/// canonical slot. A typed or uncovered buffer and a texture get a slot;
/// the rest name none.
pub(crate) fn describe(view: &View, i: u32, generation: u32) -> u32 {
    let k = kind(view);
    let word = bits(view, k, in_place);
    let now = match k {
        Kind::Buffer if typed(view) || word & RECORD_UNCOVERED != 0 => true,
        Kind::Texture => false,
        Kind::Buffer | Kind::Structure | Kind::Other => return word,
    };
    word | canon().map_or(0, |c| c.slot(key_of(i, generation), now))
}

/// Whether the card reads and writes `[start, start + len)` in place: a region
/// holds it and no copy of ours does. A copy of the same bytes is what the rest
/// of the host reads (vertex fetch, views through slots) and brings up to date;
/// writes in place would not reach it.
fn in_place(start: u64, len: u64) -> bool {
    crate::records_memory::covered(start, len) && !crate::shadow::copied(start, len)
}

/// A covered buffer record (word 3 [`RECORD_BUFFER`], no slot) at `handle` whose
/// range is no longer read in place ([`in_place`]: a copy was made of it since it
/// was described): described again, [`RECORD_UNCOVERED`] with its canonical slot,
/// word 3 rewritten in title memory. Returns the record's words as they are now
/// (unchanged where it is still read in place).
pub(crate) fn recheck_covered(c: &Canon, handle: u64, words: &[u32; 4]) -> [u32; 4] {
    if words[3] & RECORD_BUFFER == 0 || words[3] & RECORD_SLOTS != 0 {
        return *words;
    }
    let Some(view) = view_at(words[1], words[2]) else {
        return *words;
    };
    let word = bits(&view, kind(&view), in_place);
    if word & RECORD_UNCOVERED == 0 {
        return *words;
    }
    let slot = c.slot(key_of(words[1], words[2]), true);
    let word = word | slot;
    put_record_view(handle, word);
    [words[0], words[1], words[2], word]
}

/// Whether a record names a view the canon has to look at: a view's tag and
/// either a texture (no buffer bit) or a buffer that names its slot.
pub(crate) fn viewed(words: &[u32; 4]) -> bool {
    words[0] == VIEW_TAG && (words[3] & RECORD_BUFFER == 0 || words[3] & RECORD_SLOTS != 0)
}

/// The canonical slot of the view the record at `handle` names (0: none).
pub(crate) fn slot_at(handle: u64) -> Option<u32> {
    let c = canon()?;
    let words = read(handle);
    if !viewed(&words) {
        return None;
    }
    Some(c.resolve(handle, &words)).filter(|&slot| slot != 0)
}

/// Title slot `index` of `heap` was written: its record's canonical slot
/// follows it.
pub(crate) fn told(heap: &Heap, index: u32, handle: u64) {
    if let Some(c) = canon()
        && let Some(cell) = heap.named.get(index as usize)
    {
        told_at(c, cell, handle);
    }
}

fn told_at<H: HostSlots>(c: &Canon<H>, cell: &AtomicU32, handle: u64) {
    let words = read(handle);
    let viewed = viewed(&words);
    if !viewed && cell.load(Relaxed) == 0 {
        return;
    }
    let mut slot = 0;
    if viewed {
        let key = key_of(words[1], words[2]);
        slot = c.resolve(handle, &words);
        if slot == cell.load(Relaxed) {
            c.touch(slot);
            return;
        }
        let mut tries = 0;
        while slot != 0 && !c.hold(slot, key) {
            tries += 1;
            slot = if tries < 4 && view_at(words[1], words[2]).is_some() {
                c.slot(key, words[3] & RECORD_BUFFER != 0)
            } else {
                0
            };
            put_record_view(handle, words[3] & !RECORD_SLOTS | slot);
        }
    }
    let old = cell.swap(slot, AcqRel);
    STATS[MOVED].fetch_add(1, Relaxed);
    if old != 0 {
        c.release(old);
    }
    // A buffer's view is made now (for a draw: its copy with it). A texture's slot
    // goes to the texture pass's queue; its view is made by that pass and by the
    // draw that reads it (`mirror_after`). Not mirrored from here, not for a draw:
    // the host would leave a placed texture for later and make the slot null,
    // wiping the neutral texture or the old view shown while the new one's
    // upload runs.
    let key = key_of(words[1], words[2]);
    if slot != 0 && c.host.quick_key(slot) != key {
        if words[3] & RECORD_BUFFER != 0 {
            c.host.mirror(slot, c.handle(slot), true);
        } else {
            c.host.told(slot, c.handle(slot));
        }
    }
    if slot != 0 && old != 0 && slot != old && words[3] & RECORD_BUFFER == 0 && c.host.stand_in(slot, old) {
        STATS[STOOD].fetch_add(1, Relaxed);
    }
}

/// Title view `(i, generation)` was released: its canonical slot shows
/// nothing from now on.
pub(crate) fn forgotten(i: u32, generation: u32) {
    if !on() {
        return;
    }
    let Some(c) = canon() else {
        return;
    };
    let key = key_of(i, generation);
    let slot = c.shards[shard_of(key)].lock().unwrap_or_else(|e| e.into_inner()).get(&key).copied();
    if let Some(slot) = slot {
        c.host.mirror(slot, c.handle(slot), false);
    }
}

/// A title view heap goes: the canonical slots it was told to hold give back
/// their holds (`told_at` takes one per told slot). Called once the heap is out
/// of the shader-visible heaps, so no round or mirror finds its cells.
pub(crate) fn release_heap(named: &[AtomicU32]) {
    // A cell holds a slot only once `told_at` has made the canon, so with none
    // held there is nothing to give back, and the canon is not made here.
    if named.iter().all(|cell| cell.load(Relaxed) == 0) {
        return;
    }
    if let Some(c) = canon() {
        release_named(c, named);
    }
}

/// Gives back the hold each non-zero cell of `named` holds on its canonical slot.
fn release_named<H: HostSlots>(c: &Canon<H>, named: &[AtomicU32]) {
    for cell in named {
        let old = cell.swap(0, AcqRel);
        if old != 0 {
            c.release(old);
        }
    }
}

/// One pass over the title's view heaps: the slots their marks name, and,
/// when `required`, a piece of each heap ([`AUDIT`]) so every slot is told
/// within a few rounds. Then the canon's idle slots are put to rest.
pub(crate) fn round(required: bool) {
    let Some(c) = canon() else {
        return;
    };
    let mut all = 0u64;
    let mut sweep = 0u32;
    title_view_heaps(|heap| {
        let (start, count) = (heap.start, heap.count());
        let marks = if crate::port_descriptors::adopted(start) {
            crate::port_descriptors::take(start).unwrap_or_default()
        } else {
            Vec::new()
        };
        let mut runs: Vec<(u32, u32)> = marks;
        if required && count != 0 {
            let first = heap.audited.load(Relaxed) % count;
            let len = AUDIT.min(count - first);
            heap.audited.store((first + len) % count, Relaxed);
            runs.push((first, len));
            sweep += count.div_ceil(AUDIT) + 1;
        }
        all += runs.iter().map(|&(_, n)| u64::from(n)).sum::<u64>();
        const A_JOB: usize = 64;
        let cells: &[AtomicU32] = &heap.named;
        crate::land::each_view(true, runs.len().div_ceil(A_JOB), &|n| {
            for &(first, len) in runs.chunks(A_JOB).nth(n).unwrap_or_default() {
                for index in first..(first + len).min(count) {
                    if let Some(cell) = cells.get(index as usize) {
                        told_at(c, cell, start + u64::from(index) * 32);
                    }
                }
            }
        });
    });
    STATS[TOLD].fetch_add(all, Relaxed);
    if required && sweep != 0 {
        let rest = 2 * sweep + 2;
        REST.store(rest, Relaxed);
        STEP.fetch_add(1, Relaxed);
        c.reclaim(AUDIT, rest, c.long(rest));
    }
}

/// Writes the row of table entry `at` (or, past the entries, shape
/// `at - RECORDS_ENTRIES`) for `view`: its title address and length, and the
/// host's word for it; zeros for none.
fn row(at: usize, view: Option<&View>) {
    if at >= ROWS {
        return;
    }
    let words = match view.map(|view| (kind(view), view)) {
        Some((Kind::Buffer, view)) => match range(view) {
            Some((start, len)) => [start as u32, (start >> 32) as u32, len.min(u64::from(u32::MAX)) as u32, host::slot_word(view)],
            None => [0; 4],
        },
        Some((Kind::Structure, view)) => {
            let at = host::view_address(view).unwrap_or(0);
            [at as u32, (at >> 32) as u32, u32::MAX, 0]
        }
        _ => [0; 4],
    };
    crate::records_memory::row(at as u32, words);
}

/// Table entry `i` was made (`Some`) or freed (`None`).
pub(crate) fn entry_made(i: u32, view: Option<&View>) {
    if on() && i < RECORDS_ENTRIES - 1 {
        row(i as usize, view);
    }
}

/// Shape `n` of placed views was made.
pub(crate) fn shape_made(n: u32, view: &View) {
    if on() {
        row(RECORDS_ENTRIES as usize + n as usize, Some(view));
    }
}

/// A buffer view read by number is made on a copy apart from title memory.
pub(crate) fn apart(address: u64, len: u64, format: u32, unordered: bool) {
    if !on() {
        return;
    }
    if STATS[APART].fetch_add(1, Relaxed) < 24 {
        tracing::warn!(
            address = format_args!("{address:#x}"),
            len,
            format,
            unordered,
            covered = crate::records_memory::covered(address, len),
            "records: a buffer view read by number is made on a copy apart from title memory"
        );
    }
}

/// A buffer view read by number that cannot be made yet (its memory has no
/// host copy): true, so the host leaves the slot unmade until it is named again.
pub(crate) fn unmade(view: &View) -> bool {
    if !on() {
        return false;
    }
    let Some((start, len)) = range(view).filter(|&(start, len)| start != 0 && len != 0) else {
        return false;
    };
    static SAID: AtomicU32 = AtomicU32::new(0);
    STATS[UNMADE].fetch_add(1, Relaxed);
    if SAID.fetch_add(1, Relaxed) < 16 {
        tracing::warn!(
            start = format_args!("{start:#x}"),
            len,
            covered = crate::records_memory::covered(start, len),
            word = format_args!("{:#x}", host::slot_word(view)),
            "records: a buffer view read by number could not be made yet; it is tried again when it is next named"
        );
    }
    true
}

/// The records' line in the frame log: what they did per frame over `frames`.
pub(crate) fn line(frames: f64) {
    if !on() {
        return;
    }
    let s: Vec<f64> = STATS.iter().map(|s| s.swap(0, Relaxed) as f64 / frames).collect();
    let (held, free) = canon().map_or((0, 0), |c| (c.next.load(Relaxed).min(c.slots), c.free.lock().unwrap_or_else(|e| e.into_inner()).len()));
    tracing::info!(
        "records per frame: {:.0} title slots told, {:.0} changed what they name, {:.1} named a view slot given away; {:.1} view slots made, {:.1} put to rest, {:.1} freed ({held} taken so far, {free} free again), {:.1} stood in for by what their slot showed; {:.0} tables looked at by draws, {:.0} of their views brought up to date ({:.0} not made yet, {:.0} written by the shader, {:.0} after the list changed, {:.0} first in the list); {:.2} buffer views by number made on a copy apart from title memory; {:.0} tables' bases given outside the tables looked at; {:.1} views by number not made for want of their memory",
        s[TOLD], s[MOVED], s[STALE], s[MADE], s[RESTED], s[FREED], s[STOOD], s[SCANNED], s[SLOW], s[FRESH], s[WRITTEN], s[AGAIN], s[FIRST], s[APART], s[UNPLANNED], s[UNMADE]
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::descriptor::constant_words;

    /// The tests that move the step clock run one at a time.
    static CLOCK: Mutex<()> = Mutex::new(());

    /// A host that remembers what the canon asks of it.
    struct Stand {
        rested: Mutex<Vec<u32>>,
        shown: Mutex<Vec<(u32, u64, bool)>>,
        told: Mutex<Vec<u32>>,
    }

    impl Stand {
        const fn new() -> Self {
            Stand { rested: Mutex::new(Vec::new()), shown: Mutex::new(Vec::new()), told: Mutex::new(Vec::new()) }
        }
    }

    impl HostSlots for Stand {
        fn mirror(&self, slot: u32, handle: u64, for_draw: bool) {
            self.shown.lock().unwrap_or_else(|e| e.into_inner()).push((slot, handle, for_draw));
        }

        fn rests(&self, slot: u32) -> bool {
            self.rested.lock().unwrap_or_else(|e| e.into_inner()).contains(&slot)
        }

        fn rest(&self, slot: u32) {
            self.rested.lock().unwrap_or_else(|e| e.into_inner()).push(slot);
        }

        fn quick_key(&self, _slot: u32) -> u64 {
            0
        }

        fn stand_in(&self, _to: u32, _from: u32) -> bool {
            false
        }

        fn told(&self, slot: u32, _handle: u64) {
            self.told.lock().unwrap_or_else(|e| e.into_inner()).push(slot);
        }
    }

    /// The key of the constant buffer view of `size` bytes at `address`, as a
    /// record names it.
    fn constant_key(address: u64, size: u32) -> u64 {
        let [i, generation] = constant_words(address, size).expect("a view a record names whole");
        key_of(i, generation)
    }

    #[test]
    fn a_view_keeps_its_slot() {
        static STAND: Stand = Stand::new();
        let mut records = vec![[0u32; 8]; 16];
        let c = Canon::with(&STAND, records.as_mut_ptr() as u64, 16);
        let key = constant_key(0x1000, 256);
        let slot = c.slot(key, false);
        assert_ne!(slot, 0, "a view is given a slot");
        assert_eq!(c.slot(key, false), slot, "the same view, the same slot");
        assert_ne!(c.slot(constant_key(0x2000, 256), false), slot, "another view, another slot");
    }

    #[test]
    fn two_holds_and_two_releases_leave_no_refs() {
        static STAND: Stand = Stand::new();
        let mut records = vec![[0u32; 8]; 16];
        let c = Canon::with(&STAND, records.as_mut_ptr() as u64, 16);
        let key = constant_key(0x1000, 256);
        let slot = c.slot(key, false);
        assert!(c.hold(slot, key));
        assert!(c.hold(slot, key));
        assert_eq!(c.refs[slot as usize].load(Relaxed), 2, "two holds");
        c.release(slot);
        c.release(slot);
        assert_eq!(c.refs[slot as usize].load(Relaxed), 0, "two releases");
    }

    #[test]
    fn reclaim_rests_an_unheld_old_slot_and_never_a_held_one() {
        let _clock = CLOCK.lock().unwrap_or_else(|e| e.into_inner());
        static STAND: Stand = Stand::new();
        let mut records = vec![[0u32; 8]; 16];
        let c = Canon::with(&STAND, records.as_mut_ptr() as u64, 16);
        const AGE: u32 = 2;
        let (held_key, free_key) = (constant_key(0x1000, 256), constant_key(0x2000, 256));
        let held = c.slot(held_key, false);
        let free = c.slot(free_key, false);
        assert!(c.hold(held, held_key));
        STEP.fetch_add(AGE, Relaxed);
        let _young = c.slot(constant_key(0x3000, 256), false);
        c.reclaim(16, AGE, u32::MAX);
        assert_eq!(
            *STAND.rested.lock().unwrap_or_else(|e| e.into_inner()),
            vec![free],
            "the unheld slot that is old enough is put to rest; the held one and the young one are not"
        );
        assert!(c.holds(free, free_key), "resting keeps the view named");
        assert!(c.holds(held, held_key));
    }

    #[test]
    fn resolve_repairs_a_stale_word_three() {
        static STAND: Stand = Stand::new();
        let mut records = vec![[0u32; 8]; 16];
        let c = Canon::with(&STAND, records.as_mut_ptr() as u64, 16);
        let key = constant_key(0x1000, 256);
        let (i, generation) = (key as u32, (key >> 32) as u32);
        // A record of the title whose word 3 names slot 9, which holds nothing.
        let mut record = [0u32; 8];
        record[..4].copy_from_slice(&[VIEW_TAG, i, generation, RECORD_BUFFER | 9]);
        let handle = record.as_ptr() as u64;
        let slot = c.resolve(handle, &read(handle));
        assert_ne!(slot, 0, "the view has a slot");
        assert_eq!(read(handle)[3], RECORD_BUFFER | slot, "word 3 now names the view's own slot");
        assert_eq!(c.resolve(handle, &read(handle)), slot, "and names it from then on");
    }

    #[test]
    fn buffer_bits_say_uncovered_only_when_the_memory_is_not_covered() {
        let covered = |start: u64, _len: u64| start == 0x1000;
        let word = |view: View| bits(&view, kind(&view), covered);
        assert_eq!(word(View::Constant(0x1000, 256)), RECORD_BUFFER, "covered memory");
        assert_eq!(word(View::Constant(0x2000, 256)), RECORD_BUFFER | RECORD_UNCOVERED, "memory outside the covered");
        assert_eq!(word(View::Constant(0, 0)), RECORD_BUFFER, "a null constant buffer reads nothing");
        let mut structured = [0u32; 10];
        structured[1] = D3D12_SRV_DIMENSION_RAYTRACING_ACCELERATION_STRUCTURE.0 as u32;
        assert_eq!(word(View::Shader(0, Some(structured))), RECORD_BUFFER, "a structure: no range to cover");
        assert_eq!(word(View::Shader(0, None)), 0, "a texture: no buffer bits");
        assert_eq!(word(View::Sampler([0; 13])), 0, "a sampler: no record bits");
    }

    /// A title view heap that goes gives back the holds its cells took, one per
    /// told slot, so the canonical slots it named can be put to rest.
    #[test]
    fn a_heap_that_goes_gives_back_its_holds() {
        static STAND: Stand = Stand::new();
        let mut records = vec![[0u32; 8]; 16];
        let c = Canon::with(&STAND, records.as_mut_ptr() as u64, 16);
        let key = constant_key(0x1000, 256);
        let (i, generation) = (key as u32, (key >> 32) as u32);
        // A title record whose word 3 names slot 9, which holds nothing: told takes
        // a hold on the view's own slot.
        let mut record = [0u32; 8];
        record[..4].copy_from_slice(&[VIEW_TAG, i, generation, RECORD_BUFFER | 9]);
        let handle = record.as_ptr() as u64;
        let named: Vec<AtomicU32> = (0..4).map(|_| AtomicU32::new(0)).collect();
        told_at(&c, &named[1], handle);
        let slot = named[1].load(Relaxed);
        assert_ne!(slot, 0, "told: the cell names the view's slot");
        assert_eq!(c.refs[slot as usize].load(Relaxed), 1, "one hold for the told slot");
        told_at(&c, &named[1], handle);
        assert_eq!(c.refs[slot as usize].load(Relaxed), 1, "told again: the same hold");
        release_named(&c, &named);
        assert_eq!(c.refs[slot as usize].load(Relaxed), 0, "the heap that goes gives its hold back");
        assert_eq!(named[1].load(Relaxed), 0, "and its cell names nothing");
    }

    /// `reclaim` ends its claim on a freed slot with [`Canon::unclaim`]. A hold that
    /// read the count before that is still in flight: its increment lands while the
    /// slot is claimed, and its undo after. `hold` makes exactly these two steps, so
    /// this drives the race deterministically (the real `hold` cannot be stopped
    /// between them).
    #[test]
    fn a_hold_that_races_a_free_does_not_wrap_the_count() {
        static STAND: Stand = Stand::new();
        let mut records = vec![[0u32; 8]; 16];
        let c = Canon::with(&STAND, records.as_mut_ptr() as u64, 16);
        let key = constant_key(0x1000, 256);
        let slot = c.slot(key, false);
        assert!(c.refs[slot as usize].compare_exchange(0, BUSY, AcqRel, Acquire).is_ok(), "reclaim claims an unheld slot");
        c.refs[slot as usize].fetch_add(1, AcqRel);
        c.unclaim(slot);
        c.refs[slot as usize].fetch_sub(1, AcqRel);
        assert_eq!(c.refs[slot as usize].load(Relaxed), 0, "the racing hold leaves no count behind");
    }

    /// Telling a title slot makes its canonical slot's view only for a buffer. A
    /// texture's slot is made by the draw that reads it (`mirror_after`: shown
    /// after its upload, the neutral texture meanwhile) and by the texture pass;
    /// a mirror from here, not for a draw, would put it back to null while it
    /// waits for that upload, which a placed texture does on the host
    /// (`HostHeap::mirror` leaves it for later and makes the slot null).
    #[test]
    fn telling_a_slot_makes_a_buffer_view_and_leaves_a_texture_to_its_draw() {
        static STAND: Stand = Stand::new();
        let mut records = vec![[0u32; 8]; 16];
        let c = Canon::with(&STAND, records.as_mut_ptr() as u64, 16);
        // A texture view (a shader view of no buffer) and a constant buffer, as the
        // title's records name them.
        let mut scratch = [0u32; 8];
        crate::descriptor::create_srv(std::ptr::null(), std::ptr::null(), std::ptr::null(), scratch.as_mut_ptr() as u64);
        let [_, ti, tg] = crate::descriptor::record_at(scratch.as_ptr() as u64).expect("a texture view's record");
        let bkey = constant_key(0x1000, 256);
        let (bi, bg) = (bkey as u32, (bkey >> 32) as u32);
        let mut texture = [0u32; 8];
        texture[..4].copy_from_slice(&[VIEW_TAG, ti, tg, 0]);
        let mut buffer = [0u32; 8];
        buffer[..4].copy_from_slice(&[VIEW_TAG, bi, bg, RECORD_BUFFER | 9]);
        let named: Vec<AtomicU32> = (0..2).map(|_| AtomicU32::new(0)).collect();
        told_at(&c, &named[0], texture.as_ptr() as u64);
        told_at(&c, &named[1], buffer.as_ptr() as u64);
        let (tslot, bslot) = (named[0].load(Relaxed), named[1].load(Relaxed));
        assert!(tslot != 0 && bslot != 0, "both are told a slot");
        let shown: Vec<u32> = STAND.shown.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|&(slot, ..)| slot).collect();
        assert!(shown.contains(&bslot), "the buffer's slot is made: {shown:?}");
        assert!(!shown.contains(&tslot), "the texture's slot is left to its draw: {shown:?}");
        let told = STAND.told.lock().unwrap_or_else(|e| e.into_inner()).clone();
        assert!(told.contains(&tslot), "the texture's slot goes to the texture pass: {told:?}");
    }
}
