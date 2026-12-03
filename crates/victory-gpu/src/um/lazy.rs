//! Lazy mapping of title memory (`VICTORY_LAZY=0` turns it off).
//!
//! The title maps its physical pages (`XMemMapPhysicalPages`) at the rate of
//! some 100,000 views of one page, into the placeholders it reserved
//! (`XMemVirtualAlloc`), and touches few of them on the processor. A page
//! made real for the processor costs a placeholder cut out, a view mapped and
//! the address-space lock the whole process shares; a page shown to the card
//! as soon as it is mapped costs the driver an entry for it that no frame
//! reads. So a mapping here ([`bind`]) is only a line in a table of the 64 KiB
//! pages of the title's addresses ([`TABLE`]): the pool that holds the page,
//! where in it, and how far it has come:
//!
//! - `BOUND`: the page is the pool's at this address, as far as the title
//!   knows. The driver shows it to the card at once (`SEEN`). Only with the
//!   broken `VICTORY_LAZY_CARD=1` is it hidden from the card (`HIDDEN`) until
//!   something the card runs reads it by address ([`want`] shows it then, with
//!   `REVEAL`).
//! - `REAL`: the processor's mapping is there too, made when the title first
//!   touched the page ([`materialize`], taken from the fault handler of
//!   `crate::watch`). A bound page that is not real is pending.
//! - `HELD`: the address is in a reservation of the title's, where a page
//!   with nothing bound is a hole ([`Piece::Hole`]).
//! - `EAGER`: the title committed memory of its own there; none of this
//!   applies to it.
//! - `BUSY`: a lock on the entry, held while its mapping changes.
//!
//! Copies of ours do not fault into pending pages: [`run`] cuts a range into
//! stretches of plain memory, of bound pages, which go through the pool's
//! window (mapped for the processor where the pool was made, for good), and
//! of holes, and `crate::safecopy`, the texture and DirectStorage code and the
//! readers of title memory go by it. What the kernel reads or writes of title
//! memory does not fault either: the pending pages of a range it is about to
//! take are made real first (`crate::watch::kernel_writing` and `reading`).
//!
//! A pool's window is read once through at low priority when the pool is made
//! ([`warm_pool`]), so that the first touch of each of its pages, which the
//! kernel faults in, is not made by a copy of ours or by the title.
//!
//! It needs a driver that keeps a mapping out of the processor's address
//! space and out of the card's view until asked (`HIDDEN`, `REVEAL`: see
//! `patches/mesa.patch`); [`probe`] and [`probe_card`] ask. Where the driver
//! does not, or with `VICTORY_SAFE_COPY=0`, nothing here is ever used and
//! title memory is mapped whole at the title's calls, as before. With
//! `VICTORY_LAZY=0` the same: no entry is made, no window is read ahead, and
//! every hook returns at once.
//!
//! From lobomfz/VIctory-xmem (`um/lazy.rs` of 2773fdfa6df5), with the
//! `VICTORY_LAZY` and `VICTORY_LAZY_CARD` switches, `start` and the fall-back
//! to whole mappings added; xmem hides pages from the card by default.

use super::*;
use std::sync::RwLock;
use std::sync::atomic::AtomicBool;

const BOUND: u64 = 1;
const REAL: u64 = 1 << 1;
const BUSY: u64 = 1 << 2;
const HELD: u64 = 1 << 3;
const EAGER: u64 = 1 << 4;
const SEEN: u64 = 1 << 5;
const POOL: u32 = 8;
const POOLS: usize = 1 << 16;
const INDEX: u32 = 24;

static TABLE: [AtomicU64; PAGES] = [const { AtomicU64::new(0) }; PAGES];
static CELLS: [AtomicU64; SPACE.1 / CELL / 64] = [const { AtomicU64::new(0) }; SPACE.1 / CELL / 64];
static WINDOWS: [AtomicUsize; POOLS] = [const { AtomicUsize::new(0) }; POOLS];
static SIZES: [AtomicU64; POOLS] = [const { AtomicU64::new(0) }; POOLS];
static WARMED: [AtomicU64; POOLS] = [const { AtomicU64::new(0) }; POOLS];
static WARMING: RwLock<()> = RwLock::new(());
static ACTIVE: AtomicBool = AtomicBool::new(false);
static LIVE: AtomicBool = AtomicBool::new(false);
static WANT: [AtomicU64; PAGES / 64] = [const { AtomicU64::new(0) }; PAGES / 64];
static ONWARD: [AtomicU64; PAGES / 64] = [const { AtomicU64::new(0) }; PAGES / 64];

const BINDS: usize = 0;
const UNBINDS: usize = 1;
const BY_TITLE: usize = 2;
const BY_US: usize = 3;
const FOR_KERNEL: usize = 4;
const READ: usize = 5;
const WRITTEN: usize = 6;
const REFUSED: usize = 7;
const NOW_BOUND: usize = 8;
const NOW_REAL: usize = 9;
const NOT_MADE: usize = 10;
const WARM: usize = 11;
const AHEAD: usize = 12;
const NOW_SEEN: usize = 13;
const SEEN_AT_ONCE: usize = 14;
const NOT_SEEN: usize = 15;
const SEEN_LATER: usize = 16;
const NOT_REVEALED: usize = 17;
static COUNTS: [AtomicU64; 18] = [const { AtomicU64::new(0) }; 18];

/// What a page held when the title mapped it ([`bind`]), counted in
/// diagnostics builds for the log line: the same page of the same pool,
/// still bound (`SAME`) or as it was before the title unmapped it (`BACK`),
/// another page (`OTHER`), or nothing known (`FRESH`); each but the last by
/// whether the processor's mapping was there (`_REAL`) or not. A `SAME` or
/// `BACK` mapping changes nothing the title or the card can see, and costs
/// the driver a mapping all the same.
#[cfg_attr(not(feature = "diagnostics"), allow(dead_code))]
mod held {
    pub const SAME_REAL: usize = 0;
    pub const SAME: usize = 1;
    pub const OTHER_REAL: usize = 2;
    pub const OTHER: usize = 3;
    pub const BACK_REAL: usize = 4;
    pub const BACK: usize = 5;
    pub const FRESH: usize = 6;
}
#[cfg(feature = "diagnostics")]
static HELD_AT_BIND: [AtomicU64; 7] = [const { AtomicU64::new(0) }; 7];
/// A page's entry (`BOUND`, `REAL`, pool and index) as its last unbind found
/// it ([`held`]'s `BACK`).
#[cfg(feature = "diagnostics")]
static LAST: [AtomicU64; PAGES] = [const { AtomicU64::new(0) }; PAGES];

/// Diagnostics: what the title's mappings are made of, for the question
/// whether an address could keep memory of its own and a mapping copy the
/// page there (`docs/page-table-holds.md`): by pool, by the GiB of the
/// title's space they land in, by how many other addresses hold the same
/// page at that moment, and whether the page is all zeros (sampled).
#[cfg(feature = "diagnostics")]
mod census {
    use std::collections::{BTreeMap, HashMap};
    use std::sync::Mutex;

    #[derive(Default)]
    pub(super) struct Census {
        live: HashMap<(u32, u64), u32>,
        pools: BTreeMap<u32, u64>,
        gib: BTreeMap<usize, u64>,
        elsewhere: [u64; 3],
        zero: u64,
    }

    static CENSUS: Mutex<Option<Census>> = Mutex::new(None);

    /// Page `index` of pool `id` is mapped at `at`; `zero`: its sampled words are.
    pub(super) fn bound(id: u32, index: u64, at: usize, zero: bool) {
        let mut guard = CENSUS.lock().unwrap_or_else(|e| e.into_inner());
        let c = guard.get_or_insert_with(Census::default);
        let live = c.live.entry((id, index)).or_default();
        c.elsewhere[(*live as usize).min(2)] += 1;
        *live += 1;
        *c.pools.entry(id).or_default() += 1;
        *c.gib.entry(at >> 30).or_default() += 1;
        c.zero += u64::from(zero);
    }

    pub(super) fn unbound(id: u32, index: u64) {
        let mut guard = CENSUS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(live) = guard.as_mut().and_then(|c| c.live.get_mut(&(id, index))) {
            *live = live.saturating_sub(1);
        }
    }

    pub(super) fn line() -> String {
        let guard = CENSUS.lock().unwrap_or_else(|e| e.into_inner());
        let Some(c) = guard.as_ref() else {
            return String::new();
        };
        let mut gib: Vec<(usize, u64)> = c.gib.iter().map(|(&g, &n)| (g, n)).collect();
        gib.sort_by_key(|g| std::cmp::Reverse(g.1));
        gib.truncate(16);
        let twice = c.live.values().filter(|&&n| n >= 2).count();
        format!(
            "; mappings since the start by pool {:?}, by GiB of the title's space {:?}, of pages mapped nowhere else {} / at one other address {} / at more {}, all zeros {}; pages mapped twice or more now {}",
            c.pools, gib, c.elsewhere[0], c.elsewhere[1], c.elsewhere[2], c.zero, twice
        )
    }
}

/// Whether page `index` of pool `id` reads zero at 64 places.
#[cfg(feature = "diagnostics")]
fn sampled_zero(id: u32, index: u64) -> bool {
    let window = WINDOWS[id as usize].load(Ordering::Relaxed);
    if window == 0 || (index + 1) * K64 as u64 > SIZES[id as usize].load(Ordering::Relaxed) {
        return false;
    }
    let page = window + index as usize * K64;
    // SAFETY: within the pool's window, which stays mapped while the pool lives.
    (0..64).all(|i| unsafe { ((page + i * 1024 + 8 * (i % 100)) as *const u64).read_volatile() } == 0)
}

/// The class of [`held`] for a page with entry `now`, last unbound as
/// `last`, that is mapped as page `index` of pool `id`.
#[cfg_attr(not(feature = "diagnostics"), allow(dead_code))]
fn held_as(now: u64, last: u64, id: u32, index: u64) -> usize {
    let wanted = u64::from(id) << POOL | index << INDEX;
    let key = |e: u64| e >> POOL << POOL;
    let real = |e: u64| usize::from(e & REAL == 0);
    if now & BOUND != 0 {
        if key(now) == wanted { held::SAME_REAL + real(now) } else { held::OTHER_REAL + real(now) }
    } else if last & BOUND != 0 && key(last) == wanted {
        held::BACK_REAL + real(last)
    } else {
        held::FRESH
    }
}

const SITES: usize = 64;
static SITE: [AtomicUsize; SITES] = [const { AtomicUsize::new(0) }; SITES];
static SITE_HITS: [AtomicU64; SITES] = [const { AtomicU64::new(0) }; SITES];

fn count(what: usize, n: u64) {
    COUNTS[what].fetch_add(n, Ordering::Relaxed);
}

fn uncount(what: usize) {
    COUNTS[what].fetch_sub(1, Ordering::Relaxed);
}

/// What a page of title memory is, as far as this table knows
/// ([`state`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Memory of the process like any other.
    Plain,
    /// In a reservation, with nothing bound: not there.
    Hole,
    /// Bound, not yet real for the processor: made so by the first touch.
    Pending,
    /// Bound, and real.
    Real,
}

/// A stretch of a range ([`run`]) and how to reach it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Piece {
    /// By its own addresses.
    Plain,
    /// In the pool's window, from this address (of the stretch's start).
    Through(usize),
    /// Not there.
    Hole,
}

/// Whether lazy pages are asked for: `VICTORY_LAZY`, on unless `0`, read once.
/// Not the same as in use ([`start`]): the driver must do as it is asked.
pub fn asked() -> bool {
    static ASKED: OnceLock<bool> = OnceLock::new();
    *ASKED.get_or_init(|| std::env::var_os("VICTORY_LAZY").is_none_or(|v| v != "0"))
}

/// Whether the table is in use: asked for, and the driver does as asked
/// ([`probe`], [`probe_card`]); known once the unified memory is loaded. Every
/// way in refuses until it is.
pub fn live() -> bool {
    LIVE.load(Ordering::Acquire)
}

/// Decides, once, whether pages are bound lazily from here on: if they are
/// asked for and the driver does as it is asked. If not, title memory is
/// mapped whole at the title's calls, as before.
pub(super) fn start(um: &Um) {
    if !asked() {
        tracing::info!("lazy pages: off (VICTORY_LAZY=0), title memory is mapped whole when the title maps it");
    } else if probe(um) && probe_card(um) {
        LIVE.store(true, Ordering::Release);
    }
}

/// Whether the driver leaves what the processor has at an address alone when
/// it is asked to show the card a mapping there (`Um::show_card`): a mark
/// written there is still read there afterwards.
fn probe(um: &Um) -> bool {
    const MARK: u64 = 0x6c61_7a79_7061_6765;
    if !crate::safecopy::on() {
        tracing::info!("lazy pages: off, copies of title memory go through the kernel");
        return false;
    }
    let at = unsafe {
        mem::VirtualAlloc(
            std::ptr::null(),
            K64,
            mem::MEM_RESERVE | mem::MEM_COMMIT,
            mem::PAGE_READWRITE,
        )
    };
    if at.is_null() {
        return false;
    }
    unsafe { at.cast::<u64>().write_volatile(MARK) };
    let mut seen = 0u64;
    let kept = um.show_card(um.anchor, K64, at as usize)
        && unsafe { crate::safecopy::copy((&raw mut seen).cast(), at.cast(), 8) }
        && seen == MARK;
    um.hide(at as usize, K64);
    unsafe { mem::VirtualFree(at, 0, mem::MEM_RELEASE) };
    if kept {
        tracing::info!(
            "lazy pages: a mapping of the title's is a line in a table; its address is mapped when the title touches it"
        );
    } else {
        tracing::warn!(
            "lazy pages: off, the driver maps title addresses for the processor whatever it is asked"
        );
    }
    kept
}

/// Whether the driver takes a mapping with `HIDDEN`, which as for [`probe`]
/// leaves the processor's address alone, and shows it to the card on
/// `REVEAL`.
fn probe_card(um: &Um) -> bool {
    const MARK: u64 = 0x6c61_7a79_6361_7264;
    let at = unsafe {
        mem::VirtualAlloc(
            std::ptr::null(),
            K64,
            mem::MEM_RESERVE | mem::MEM_COMMIT,
            mem::PAGE_READWRITE,
        )
    };
    if at.is_null() {
        return false;
    }
    unsafe { at.cast::<u64>().write_volatile(MARK) };
    let mut seen = 0u64;
    let kept = um.show_as(um.anchor, 0, K64, at as usize, HIDDEN)
        && unsafe { crate::safecopy::copy((&raw mut seen).cast(), at.cast(), 8) }
        && seen == MARK
        && um.reveal(at as usize, K64);
    um.hide(at as usize, K64);
    unsafe { mem::VirtualFree(at, 0, mem::MEM_RELEASE) };
    if kept {
        tracing::info!(
            "lazy pages: the card is shown a mapping of the title's when something it runs reads the memory by address"
        );
    } else {
        tracing::warn!(
            "lazy pages: off, the driver shows the card every mapping at once"
        );
    }
    kept
}

fn wanted(page: usize) -> bool {
    WANT[page / 64].load(Ordering::Acquire) & 1 << (page % 64) != 0
}

/// `VICTORY_LAZY_CARD=1` (off by default, and BROKEN): bound pages are hidden
/// from the card until a binding asks for them ([`want`]), as in xmem. Here
/// the card reads pages nothing asks for (records' whole-chunk views,
/// structure views, addresses shaders compute), and the driver keeps the old
/// mapping of a hidden page for the card (`keep`): with it on, the ground and
/// buildings of a newer retail game's world are gone or black (run cr-lazy,
/// 2026-11-29), at a frame time that is no gain. Off: every mapping is shown
/// to the card at once and only the processor's side is lazy.
fn card_lazy() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_LAZY_CARD").is_some_and(|v| v == "1"))
}

fn reveal(page: usize) {
    let seen = TABLE[page].load(Ordering::Acquire);
    if seen & BUSY == 0 && seen & (BOUND | EAGER | SEEN) != BOUND {
        return;
    }
    let entry = lock(page);
    if entry & (BOUND | EAGER | SEEN) != BOUND {
        unlock(page, entry);
        return;
    }
    let shown = get().is_some_and(|um| um.reveal(page << 16, K64));
    unlock(page, if shown { entry | SEEN } else { entry });
    if shown {
        count(SEEN_LATER, 1);
        count(NOW_SEEN, 1);
    } else if COUNTS[NOT_REVEALED].fetch_add(1, Ordering::Relaxed) < 8 {
        tracing::warn!(
            at = format_args!("{:#x}", page << 16),
            "lazy pages: a page the card is to read could not be shown to it"
        );
    }
}

/// The card is to read `[at, at + len)` by address: the pages of it that are
/// bound are shown to it, and those bound later are shown at once. Never with
/// a lock of [`Um`] held: showing a page takes the entry's lock, and a
/// mapping holds that while it takes [`Um`]'s.
pub(crate) fn want(at: usize, len: usize) {
    if !live() || len == 0 || at >= SPACE.1 {
        return;
    }
    let (first, last) = (at >> 16, (at.saturating_add(len).min(SPACE.1) - 1) >> 16);
    for word in first / 64..=last / 64 {
        let low = if word == first / 64 { first % 64 } else { 0 };
        let high = if word == last / 64 { last % 64 } else { 63 };
        let mask = (u64::MAX << low) & (u64::MAX >> (63 - high));
        if WANT[word].load(Ordering::Relaxed) & mask == mask {
            continue;
        }
        let mut new = mask & !WANT[word].fetch_or(mask, Ordering::AcqRel);
        while new != 0 {
            reveal(word * 64 + new.trailing_zeros() as usize);
            new &= new - 1;
        }
    }
}

/// [`want`] for an address the card is to read on from, as far as the title's
/// addresses go in one piece ([`super::reach`], at most 1 GiB): once for each
/// page asked from.
pub(crate) fn want_onward(at: usize) {
    if !live() || at >= SPACE.1 {
        return;
    }
    let (word, bit) = ((at >> 16) / 64, 1u64 << ((at >> 16) % 64));
    if ONWARD[word].load(Ordering::Relaxed) & bit != 0 {
        return;
    }
    let end = (super::reach(at as u64) as usize).min(at.saturating_add(1 << 30));
    want(at, end.saturating_sub(at).max(CELL - at % CELL));
    ONWARD[word].fetch_or(bit, Ordering::Release);
}

fn marked(at: usize) -> bool {
    let cell = at / CELL;
    CELLS[cell / 64].load(Ordering::Relaxed) & 1 << (cell % 64) != 0
}

fn mark(at: usize, len: usize) {
    for cell in at / CELL..(at + len).div_ceil(CELL) {
        let bit = 1 << (cell % 64);
        if CELLS[cell / 64].load(Ordering::Relaxed) & bit == 0 {
            CELLS[cell / 64].fetch_or(bit, Ordering::Release);
        }
    }
    ACTIVE.store(true, Ordering::Release);
}

fn lock(page: usize) -> u64 {
    let mut spins = 0u32;
    loop {
        let entry = TABLE[page].fetch_or(BUSY, Ordering::AcqRel);
        if entry & BUSY == 0 {
            return entry;
        }
        spins += 1;
        if spins < 64 {
            std::hint::spin_loop();
        } else {
            std::thread::yield_now();
        }
    }
}

fn unlock(page: usize, entry: u64) {
    TABLE[page].store(entry & !BUSY, Ordering::Release);
}

fn kind(entry: u64) -> Kind {
    if entry & EAGER != 0 {
        Kind::Plain
    } else if entry & BOUND != 0 {
        if entry & REAL != 0 {
            Kind::Real
        } else {
            Kind::Pending
        }
    } else if entry & HELD != 0 {
        Kind::Hole
    } else {
        Kind::Plain
    }
}

fn through(entry: u64, at: usize) -> Option<usize> {
    if entry & (BOUND | EAGER) != BOUND {
        return None;
    }
    let window = WINDOWS[(entry >> POOL) as usize & (POOLS - 1)].load(Ordering::Acquire);
    (window != 0).then(|| window + (entry >> INDEX) as usize * K64 + (at & (K64 - 1)))
}

fn entry(at: usize) -> u64 {
    if at >= SPACE.1 || !ACTIVE.load(Ordering::Relaxed) {
        return 0;
    }
    TABLE[at >> 16].load(Ordering::Acquire)
}

/// What the page at `at` is.
pub fn state(at: usize) -> Kind {
    kind(entry(at))
}

/// Whether the page at `at` is bound and not yet real for the processor.
pub(crate) fn pending(at: usize) -> bool {
    state(at) == Kind::Pending
}

/// Whether a 4 MiB cell of `[at, at + len)` has ever held a page of this
/// table: if not, nothing in the range is anything but [`Piece::Plain`].
pub(crate) fn touches(at: usize, len: usize) -> bool {
    if !ACTIVE.load(Ordering::Relaxed) || at >= SPACE.1 || len == 0 {
        return false;
    }
    let end = at.saturating_add(len).min(SPACE.1);
    (at / CELL..end.div_ceil(CELL))
        .any(|cell| CELLS[cell / 64].load(Ordering::Relaxed) & 1 << (cell % 64) != 0)
}

/// The first stretch of `[at, at + most)` that is one thing, and its length:
/// plain memory, bound pages that follow one another in one pool (with the
/// address of the stretch's start in the pool's window), or holes.
pub(crate) fn run(at: usize, most: usize) -> (Piece, usize) {
    if most == 0 || at >= SPACE.1 || !ACTIVE.load(Ordering::Relaxed) {
        return (Piece::Plain, most);
    }
    let last = at.saturating_add(most).min(SPACE.1);
    if !marked(at) {
        let mut end = (at / CELL + 1) * CELL;
        while end < last && !marked(end) {
            end += CELL;
        }
        return (
            Piece::Plain,
            if end >= SPACE.1 {
                most
            } else {
                most.min(end - at)
            },
        );
    }
    let first = TABLE[at >> 16].load(Ordering::Acquire);
    let mut end = (at | (K64 - 1)) + 1;
    let next = |end: usize| TABLE[end >> 16].load(Ordering::Acquire);
    let piece = match (kind(first), through(first, at)) {
        (Kind::Pending | Kind::Real, Some(window)) => {
            while end < last && through(next(end), end) == Some(window + (end - at)) {
                end += K64;
            }
            Piece::Through(window)
        }
        (Kind::Hole, _) => {
            while end < last && kind(next(end)) == Kind::Hole {
                end += K64;
            }
            Piece::Hole
        }
        _ => {
            while end < last && marked(end) && {
                let e = next(end);
                kind(e) != Kind::Hole && through(e, end).is_none()
            } {
                end += K64;
            }
            Piece::Plain
        }
    };
    (piece, most.min(end - at))
}

/// Where `[at, at + len)` is in a pool's window, if all of it is, in one
/// piece.
pub fn linear(at: usize, len: usize) -> Option<usize> {
    match run(at, len) {
        (Piece::Through(window), n) if n == len && len != 0 => Some(window),
        _ => None,
    }
}

/// Whether all of `[at, at + len)` is there (bound) or not (a hole), if it is
/// all one or the other; `None` if some of it is plain memory, or nothing in
/// it is of this table.
pub(crate) fn there(at: usize, len: usize) -> Option<bool> {
    if !touches(at, len) {
        return None;
    }
    let mut done = 0;
    while done < len {
        match run(at + done, len - done) {
            (Piece::Through(_), n) => done += n,
            (Piece::Hole, _) => return Some(false),
            (Piece::Plain, _) => return None,
        }
    }
    Some(true)
}

/// How much of `[at, at + most)` from `at` on is bound (pending or real).
pub(crate) fn contiguous(at: usize, most: usize) -> usize {
    match run(at, most) {
        (Piece::Through(_), n) => n,
        _ => 0,
    }
}

/// The pages `n` that the fault handler made real ahead of the one that
/// faulted.
pub(crate) fn touched_ahead(pages: u64) {
    count(AHEAD, pages);
}

/// Whether all of `[at, at + len)` is bound.
pub fn bound(at: usize, len: usize) -> bool {
    there(at, len) == Some(true)
}

/// How much of `[at, at + most)` from `at` on is bound, over any number of
/// pools.
pub fn bound_run(at: usize, most: usize) -> usize {
    match run(at, most) {
        (Piece::Through(_), n) => {
            let mut done = n;
            while done < most {
                match run(at + done, most - done) {
                    (Piece::Through(_), n) => done += n,
                    _ => break,
                }
            }
            done
        }
        _ => 0,
    }
}

/// Writes `data` at `at` (bound or plain pages); false if a page is not
/// there.
pub fn put(at: usize, data: &[u8]) -> bool {
    data.is_empty() || unsafe { crate::safecopy::copy(at as *mut u8, data.as_ptr(), data.len()) }
}

pub(crate) fn read_through(n: usize) {
    count(READ, n as u64);
}

pub(crate) fn wrote_through(n: usize) {
    count(WRITTEN, n as u64);
}

pub(crate) fn refused() {
    count(REFUSED, 1);
}

fn aligned(at: usize, len: usize) -> bool {
    (at | len) & (K64 - 1) == 0 && len != 0 && inside(at, len)
}

/// The title reserved `[at, at + len)` for pages it maps later: until a page
/// is bound there it is a hole.
pub fn reserved(at: usize, len: usize) {
    if !live() || !aligned(at, len) {
        return;
    }
    mark(at, len);
    for page in at >> 16..(at + len) >> 16 {
        TABLE[page].fetch_or(HELD, Ordering::AcqRel);
    }
}

/// The reservation `[at, at + len)` is freed. What is still bound there is
/// unmapped.
pub(super) fn released(at: usize, len: usize) {
    if !ACTIVE.load(Ordering::Relaxed) || !aligned(at, len) || !touches(at, len) {
        return;
    }
    let mut left = 0u64;
    for page in at >> 16..(at + len) >> 16 {
        if TABLE[page].load(Ordering::Acquire) & BOUND != 0 {
            left += 1;
            unbind(page << 16, K64);
        }
        TABLE[page].fetch_and(BUSY, Ordering::AcqRel);
        WANT[page / 64].fetch_and(!(1 << (page % 64)), Ordering::AcqRel);
        ONWARD[page / 64].fetch_and(!(1 << (page % 64)), Ordering::AcqRel);
    }
    if left != 0 {
        tracing::warn!(
            at = format_args!("{at:#x}"),
            len,
            pages = left,
            "lazy pages: a reservation freed with pages still mapped in it; they were unmapped"
        );
    }
}

/// The title committed (`set`) memory of its own in `[at, at + len)`, or
/// freed or decommitted it: what lies in a reservation is plain memory while
/// it is.
pub fn eager(at: usize, len: usize, set: bool) {
    if !ACTIVE.load(Ordering::Relaxed) || len == 0 || !inside(at, len) || !touches(at, len) {
        return;
    }
    for page in at >> 16..(at + len).div_ceil(K64) {
        let entry = TABLE[page].load(Ordering::Acquire);
        if set && entry & HELD != 0 && entry & EAGER == 0 {
            TABLE[page].fetch_or(EAGER, Ordering::AcqRel);
        } else if !set && entry & EAGER != 0 {
            TABLE[page].fetch_and(!EAGER, Ordering::AcqRel);
        }
    }
}

/// The title maps pages `offset..` of pool `id` at `[at, at + len)`. `None`
/// if this table does not take them (not in use, not 64 KiB pages, or the
/// title has committed memory of its own there): they are mapped the plain
/// way. Else whether the driver took the mapping.
pub fn bind(id: u32, offset: u64, len: usize, at: usize) -> Option<bool> {
    if !live() || !aligned(at, len) || offset as usize & (K64 - 1) != 0 || id as usize >= POOLS {
        return None;
    }
    let first = at >> 16;
    let was: Vec<u64> = (first..first + (len >> 16)).map(lock).collect();
    if was.iter().any(|e| e & EAGER != 0) {
        for (k, &e) in was.iter().enumerate() {
            unlock(first + k, e);
        }
        return None;
    }
    mark(at, len);
    let kind = |k: usize| (was[k] & (BOUND | REAL) == BOUND | REAL, !card_lazy() || wanted(first + k));
    let mut ok = true;
    let mut k = 0;
    while k < was.len() {
        let (touched, seen) = kind(k);
        let n = (k..was.len())
            .take_while(|&i| kind(i) == (touched, seen))
            .count();
        let (base, from) = (at + k * K64, offset + (k * K64) as u64);
        let protection = if touched { READ_WRITE } else { 0 } | if seen { 0 } else { HIDDEN };
        let shown = super::map(id, from, n * K64, base, protection);
        if shown {
            count(if seen { SEEN_AT_ONCE } else { NOT_SEEN }, n as u64);
        }
        if !shown {
            super::unalias(base, n * K64);
        }
        for i in 0..n {
            let e = was[k + i];
            #[cfg(feature = "diagnostics")]
            HELD_AT_BIND[held_as(e, LAST[first + k + i].load(Ordering::Relaxed), id, (from >> 16) + i as u64)]
                .fetch_add(1, Ordering::Relaxed);
            #[cfg(feature = "diagnostics")]
            {
                if e & BOUND != 0 {
                    census::unbound((e >> POOL) as u32 & 0xffff, e >> INDEX);
                }
                if shown {
                    let index = (from >> 16) + i as u64;
                    census::bound(id, index, base + i * K64, sampled_zero(id, index));
                }
            }
            let page_at = base + i * K64;
            if touched {
                let mut old = 0;
                unsafe {
                    if shown {
                        mem::VirtualProtect(
                            page_at as *const c_void,
                            K64,
                            mem::PAGE_READWRITE,
                            &mut old,
                        );
                    } else {
                        mem::VirtualFree(
                            page_at as *mut c_void,
                            K64,
                            mem::MEM_RELEASE | mem::MEM_PRESERVE_PLACEHOLDER,
                        );
                    }
                }
            }
            if e & (BOUND | SEEN) == BOUND | SEEN {
                uncount(NOW_SEEN);
            }
            let now = if shown {
                if e & BOUND == 0 {
                    count(NOW_BOUND, 1);
                }
                if seen {
                    count(NOW_SEEN, 1);
                }
                e & (HELD | REAL)
                    | BOUND
                    | if seen { SEEN } else { 0 }
                    | (id as u64) << POOL
                    | ((from >> 16) + i as u64) << INDEX
            } else {
                if e & BOUND != 0 {
                    uncount(NOW_BOUND);
                }
                if touched {
                    uncount(NOW_REAL);
                }
                e & HELD
            };
            unlock(first + k + i, now);
        }
        ok &= shown;
        k += n;
    }
    count(BINDS, was.len() as u64);
    Some(ok)
}

/// The title unmaps `[at, at + len)`. `None` if no page of it is bound here:
/// nothing was done. Else whether the driver and the host did as asked; the
/// pages that were real are placeholders again.
pub fn unbind(at: usize, len: usize) -> Option<bool> {
    if !live() || !aligned(at, len) {
        return None;
    }
    let first = at >> 16;
    let was: Vec<u64> = (first..first + (len >> 16)).map(lock).collect();
    if !was.iter().any(|e| e & BOUND != 0) {
        for (k, &e) in was.iter().enumerate() {
            unlock(first + k, e);
        }
        return None;
    }
    let mut ok = super::unalias(at, len);
    for (k, &e) in was.iter().enumerate() {
        if e & BOUND != 0 {
            #[cfg(feature = "diagnostics")]
            LAST[first + k].store(e & (BOUND | REAL) | e >> POOL << POOL, Ordering::Relaxed);
            #[cfg(feature = "diagnostics")]
            census::unbound((e >> POOL) as u32 & 0xffff, e >> INDEX);
            uncount(NOW_BOUND);
            count(UNBINDS, 1);
        }
        if e & (BOUND | SEEN) == BOUND | SEEN {
            uncount(NOW_SEEN);
        }
        if e & (BOUND | REAL) == BOUND | REAL {
            uncount(NOW_REAL);
            ok &= unsafe {
                mem::VirtualFree(
                    (at + k * K64) as *mut c_void,
                    K64,
                    mem::MEM_RELEASE | mem::MEM_PRESERVE_PLACEHOLDER,
                )
            } != 0;
        }
        unlock(first + k, e & (HELD | EAGER));
    }
    Some(ok)
}

fn reserve(base: usize) -> bool {
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let commit = || unsafe {
        mem::VirtualAlloc2(
            GetCurrentProcess(),
            base as *const c_void,
            K64,
            mem::MEM_RESERVE | mem::MEM_COMMIT | mem::MEM_REPLACE_PLACEHOLDER,
            mem::PAGE_NOACCESS,
            std::ptr::null_mut(),
            0,
        ) as usize
            == base
    };
    commit() || {
        unsafe {
            mem::VirtualFree(
                base as *mut c_void,
                K64,
                mem::MEM_RELEASE | mem::MEM_PRESERVE_PLACEHOLDER,
            )
        };
        commit()
    }
}

/// `VICTORY_LAZY_TOUCH=1`: a page made real is read once at its first byte
/// before it is handed back. The kernel fills the processor's page table
/// forward from the address a fault lands on, sixteen 4 KiB pages at most
/// (TTM's prefault): from the first byte that is the whole 64 KiB page in one
/// fault, where the title's own touches, anywhere in the page, come back for
/// the rest of it. Each fault waits for the card's address space while a
/// submission holds it. On the camera sweep (2026-12-03, one run each) the
/// title's main thread took 1.18 faults a page made real against 1.94, its
/// faults on a page already faulted fell from 132,000 to 19,000, the time in
/// faults from 27.8 to 13.4 s and those of 5 ms or more from 1,171 to 470.
/// Off by default: with it the frames were no shorter, and somewhat longer in
/// both of two alternated pairs (mean 46.4 and 47.5 ms against 44.3 and 45.7,
/// median p99 98.7 and 102.8 against 93.6 and 93.7).
fn touch_made() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_LAZY_TOUCH").is_some_and(|v| v == "1"))
}

fn make(entry: u64, base: usize) -> bool {
    let Some(um) = get() else {
        return false;
    };
    let id = (entry >> POOL) as usize & (POOLS - 1);
    let memory = um
        .state()
        .pools
        .get(id)
        .and_then(|pool| pool.as_ref())
        .map(|pool| pool.memory);
    let Some(memory) = memory else {
        return false;
    };
    if !reserve(base) {
        return false;
    }
    let protection = READ_WRITE | if entry & SEEN == 0 { HIDDEN } else { 0 };
    if !um.show_as(memory, (entry >> INDEX) * K64 as u64, K64, base, protection) {
        unsafe {
            mem::VirtualFree(
                base as *mut c_void,
                K64,
                mem::MEM_RELEASE | mem::MEM_PRESERVE_PLACEHOLDER,
            )
        };
        return false;
    }
    let mut old = 0;
    unsafe { mem::VirtualProtect(base as *const c_void, K64, mem::PAGE_READWRITE, &mut old) };
    if touch_made() {
        // SAFETY: the page was mapped readable and writable just above.
        unsafe { (base as *const u8).read_volatile() };
    }
    true
}

/// Makes the page at `at` real for the processor, if it is bound and not yet:
/// whether the processor can use it now.
pub(crate) fn materialize(at: usize) -> bool {
    if at >= SPACE.1 || !ACTIVE.load(Ordering::Relaxed) {
        return false;
    }
    let page = at >> 16;
    let entry = lock(page);
    if entry & (BOUND | EAGER) != BOUND {
        unlock(page, entry);
        return false;
    }
    if entry & REAL != 0 {
        unlock(page, entry);
        return true;
    }
    let made = make(entry, page << 16);
    unlock(page, if made { entry | REAL } else { entry });
    if made {
        count(NOW_REAL, 1);
    } else if COUNTS[NOT_MADE].fetch_add(1, Ordering::Relaxed) < 8 {
        tracing::warn!(
            at = format_args!("{at:#x}"),
            error = %std::io::Error::last_os_error(),
            "lazy pages: a page the title touched could not be mapped at its address"
        );
    }
    made
}

/// Calls `f` with the address of each page of `[at, at + len)` that is
/// pending.
pub(crate) fn each_pending(at: usize, len: usize, mut f: impl FnMut(usize)) {
    if !ACTIVE.load(Ordering::Relaxed) || at >= SPACE.1 || len == 0 {
        return;
    }
    let end = at.saturating_add(len).min(SPACE.1);
    let mut page = at & !(K64 - 1);
    while page < end {
        if !marked(page) {
            page = (page / CELL + 1) * CELL;
            continue;
        }
        if kind(TABLE[page >> 16].load(Ordering::Acquire)) == Kind::Pending {
            f(page);
        }
        page += K64;
    }
}

/// `n` pages made real for the kernel, which does not fault into pages that
/// are not.
pub(crate) fn for_kernel(n: u64) {
    count(FOR_KERNEL, n);
}

fn image() -> (usize, usize) {
    static RANGE: OnceLock<(usize, usize)> = OnceLock::new();
    *RANGE.get_or_init(|| {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        let base = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
        if base == 0 {
            return (0, 0);
        }
        let size = unsafe {
            let header = base + ((base + 0x3c) as *const u32).read_unaligned() as usize;
            ((header + 0x50) as *const u32).read_unaligned() as usize
        };
        (base, base + size)
    })
}

/// A page was made real because the instruction at `rip` touched it: counted
/// by whether the instruction is ours or the title's, and by where.
pub(crate) fn touched(rip: usize) {
    let (base, end) = image();
    let ours = (base..end).contains(&rip);
    count(if ours { BY_US } else { BY_TITLE }, 1);
    if rip == 0 {
        return;
    }
    let key = if ours { rip - base } else { rip | 1 << 63 };
    for probe in 0..SITES {
        let slot = ((key.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 58) + probe) % SITES;
        let held = SITE[slot]
            .compare_exchange(0, key, Ordering::AcqRel, Ordering::Acquire)
            .unwrap_or_else(|held| held);
        if held == 0 || held == key {
            SITE_HITS[slot].fetch_add(1, Ordering::Relaxed);
            return;
        }
    }
}

pub(super) fn pool_opened(id: usize, window: usize, bytes: u64) {
    if live() && id < POOLS {
        SIZES[id].store(bytes, Ordering::Release);
        WINDOWS[id].store(window, Ordering::Release);
    }
}

/// What the pool's memory is not freed under: the warming of its window.
pub(super) struct Closed(#[allow(dead_code)] Option<std::sync::RwLockWriteGuard<'static, ()>>);

/// The pool `id` is about to be freed: its window is no more one, and the
/// warming of it, if it is under way, is waited for.
pub(super) fn pool_closing(id: usize) -> Closed {
    if id >= POOLS {
        return Closed(None);
    }
    WINDOWS[id].store(0, Ordering::Release);
    SIZES[id].store(0, Ordering::Release);
    if WARMED[id].swap(0, Ordering::AcqRel) == 0 {
        return Closed(None);
    }
    Closed(Some(WARMING.write().unwrap_or_else(|e| e.into_inner())))
}

/// Reads the window of pool `id` through once, in a thread of its own at low
/// priority, ahead of its first use.
pub fn warm_pool(id: u32) {
    const STEP: usize = 256;
    static TURN: AtomicU64 = AtomicU64::new(1);
    let id = id as usize;
    if !live() || id >= POOLS {
        return;
    }
    let (window, bytes) = (
        WINDOWS[id].load(Ordering::Acquire),
        SIZES[id].load(Ordering::Acquire) as usize,
    );
    if window == 0 || bytes == 0 {
        return;
    }
    let turn = TURN.fetch_add(1, Ordering::Relaxed);
    WARMED[id].store(turn, Ordering::Release);
    let spawned = std::thread::Builder::new()
        .name("pool warm".into())
        .spawn(move || {
            use windows_sys::Win32::System::Threading::{
                GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
            };
            unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
            let started = crate::clock::Instant::now();
            let mut at = 0;
            while at < bytes {
                let warming = WARMING.read().unwrap_or_else(|e| e.into_inner());
                if WARMED[id].load(Ordering::Acquire) != turn {
                    return;
                }
                let end = (at + STEP * K64).min(bytes);
                while at < end {
                    unsafe { ((window + at) as *const u8).read_volatile() };
                    at += K64;
                }
                drop(warming);
            }
            count(WARM, (bytes >> 20) as u64);
            tracing::info!(
                id,
                mb = bytes >> 20,
                ms = started.elapsed().as_millis() as u64,
                "lazy pages: a pool's window touched whole, ahead of its first use"
            );
        });
    if spawned.is_err() {
        WARMED[id].store(0, Ordering::Release);
    }
}

pub(super) fn line() -> Option<String> {
    use std::fmt::Write;
    if !ACTIVE.load(Ordering::Relaxed) {
        return None;
    }
    let n: Vec<u64> = COUNTS.iter().map(|c| c.load(Ordering::Relaxed)).collect();
    let mut sites: Vec<(u64, usize)> = SITE
        .iter()
        .zip(&SITE_HITS)
        .map(|(site, hits)| (hits.load(Ordering::Relaxed), site.load(Ordering::Relaxed)))
        .filter(|&(hits, site)| hits != 0 && site != 0)
        .collect();
    sites.sort_unstable_by(|a, b| b.cmp(a));
    let mut from = String::new();
    for (hits, site) in sites.into_iter().take(12) {
        if site >> 63 != 0 {
            let _ = write!(from, " title {:#x}={hits}", site & !(1 << 63));
        } else {
            let _ = write!(from, " exe+{site:#x}={hits}");
        }
    }
    let card = format!(
        "; {} of the mapped shown to the card, since the start {} at once, {} not, {} of those when first read",
        n[NOW_SEEN], n[SEEN_AT_ONCE], n[NOT_SEEN], n[SEEN_LATER]
    );
    #[cfg(feature = "diagnostics")]
    let card = {
        let h: Vec<u64> = HELD_AT_BIND.iter().map(|c| c.load(Ordering::Relaxed)).collect();
        format!(
            "{card}; of the mappings since the start, by what the page held (not yet at the title's address + at it): the same page still mapped {}+{}, another page {}+{}, the same page as before its unmapping {}+{}, nothing known {}",
            h[held::SAME], h[held::SAME_REAL], h[held::OTHER], h[held::OTHER_REAL], h[held::BACK], h[held::BACK_REAL], h[held::FRESH]
        ) + &census::line()
            + &{
                // Pages a binding asked the card to read, by GiB.
                let mut asked = std::collections::BTreeMap::<usize, u32>::new();
                for (word, bits) in WANT.iter().enumerate() {
                    let n = bits.load(Ordering::Relaxed).count_ones();
                    if n != 0 {
                        *asked.entry(word * 64 >> 14).or_default() += n;
                    }
                }
                format!("; pages bindings asked the card to read, by GiB {asked:?}")
            }
    };
    Some(format!(
        "lazy pages: {} mapped in the table, {} of them at the title's address{card}; since the start {} mappings and {} unmappings, {} pages touched by the title, {} by us, {} beside those, {} for the kernel ({} failed); {} MiB read and {} MiB written through pool windows, {} copies stopped at an unmapped page; {} MiB of windows touched ahead; touched from:{from}",
        n[NOW_BOUND],
        n[NOW_REAL],
        n[BINDS],
        n[UNBINDS],
        n[BY_TITLE],
        n[BY_US],
        n[AHEAD],
        n[FOR_KERNEL],
        n[NOT_MADE],
        n[READ] >> 20,
        n[WRITTEN] >> 20,
        n[REFUSED],
        n[WARM]
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a mapping finds at its page, told apart by the entry it locks and
    /// by what the last unmapping left.
    #[test]
    fn a_mapping_is_told_by_what_its_page_held() {
        let entry = |id: u64, index: u64, bits: u64| id << POOL | index << INDEX | bits;
        let none = 0;
        // Still bound: the pool and the index decide, other bits do not.
        assert_eq!(held_as(entry(3, 7, BOUND | REAL | SEEN | HELD), none, 3, 7), held::SAME_REAL);
        assert_eq!(held_as(entry(3, 7, BOUND | HELD), none, 3, 7), held::SAME);
        assert_eq!(held_as(entry(3, 8, BOUND | REAL), none, 3, 7), held::OTHER_REAL);
        assert_eq!(held_as(entry(4, 7, BOUND), none, 3, 7), held::OTHER);
        // A bound page is not asked what it held before.
        assert_eq!(held_as(entry(4, 7, BOUND), entry(3, 7, BOUND | REAL), 3, 7), held::OTHER);
        // Unbound (a reservation's hole): what the last unmapping found.
        assert_eq!(held_as(HELD, entry(3, 7, BOUND | REAL), 3, 7), held::BACK_REAL);
        assert_eq!(held_as(HELD, entry(3, 7, BOUND), 3, 7), held::BACK);
        assert_eq!(held_as(HELD, entry(3, 6, BOUND | REAL), 3, 7), held::FRESH);
        assert_eq!(held_as(HELD, none, 0, 0), held::FRESH);
    }
}
