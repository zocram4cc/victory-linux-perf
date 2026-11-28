//! List calls that only write down their arguments (`VICTORY_THIN=1`); what
//! they mean is worked out by threads of ours, beside the title's.
//!
//! Why: the title makes 45,000 to 60,000 list calls a frame. Each was
//! translated inside the call, 3.5 us of it, 160 to 190 ms of processor time a
//! frame on the title's five recording threads; its own code between the calls
//! is a tenth of that. Nothing else of the title's frame could go on
//! meanwhile: recording took 55 of 65 ms, and behind it the card stood idle
//! for half the frame (timeline waits-3). On the console such a call writes a
//! few words into the list's memory and the card reads them when the list
//! runs. So it is here now: a call appends its arguments (and copies of what
//! they point at) to a stream of words; threads of ours run the stream, call
//! by call and in order, through the list methods there were before, on a list
//! of ours ([`Recording::back`]) that the title never sees. They begin while
//! the title still records (every [`CHUNK`] words are handed over), several
//! lists at a time. A submission goes into the line of submissions
//! (`crate::queue::behind`) as it was made, by the recordings' names; the
//! thread that serves the line goes on with it when they are translated.
//!
//! What may be looked at later than before, and why that is all right: all
//! that the card of the console looks at when the list runs (descriptor heaps,
//! constants, upload memory, indirect arguments): it must stay as it is until
//! the list has run, and no fence behind the list is set before. What D3D12
//! reads at the call is copied at the call: the arrays and structures passed,
//! and the render target and depth views, whose slots may be written again
//! right after. Objects named (pipelines, resources) must live until the list
//! has run; a recording the title resets or releases without submitting it is
//! not run any further.

use super::*;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::*};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

use crate::descriptor::RtvRecord;
use crate::draw::{IndexView, VertexView};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D12::D3D12_VIEWPORT;

/// Words after which a stream is handed to the translating threads.
const CHUNK: usize = 1024;

/// Whether list calls are only written down (`VICTORY_THIN=1`; needs the line
/// of submissions, which it turns on).
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        wanted() && crate::host::host().is_some() && crate::queue::line_on() && {
            start();
            true
        }
    })
}

/// Whether it is asked for.
pub(crate) fn wanted() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_THIN").is_some_and(|v| v == "1"))
}

/// What a title list keeps: the recording being written and the words of it
/// not handed over yet.
#[derive(Default)]
pub(super) struct Front {
    recording: Option<Arc<Recording>>,
    words: Vec<u64>,
    closed: bool,
    submitted: bool,
}

impl Drop for Front {
    fn drop(&mut self) {
        self.leave();
    }
}

impl Front {
    /// Lets go of the recording there is: one never submitted is not run any
    /// further.
    fn leave(&mut self) {
        if let Some(recording) = self.recording.take()
            && !self.submitted
        {
            recording.abandoned.store(true, Release);
        }
        self.words.clear();
    }

    /// Begins a recording, with `pipeline` bound.
    pub(super) fn begin(&mut self, kind: u32, pipeline: This) {
        self.leave();
        self.recording = Some(Arc::new(Recording::new(kind)));
        self.closed = false;
        self.submitted = false;
        self.put(RESET, &[pipeline as u64]);
    }

    #[inline]
    fn put(&mut self, op: u64, args: &[u64]) {
        if self.closed || self.recording.is_none() {
            return;
        }
        self.words.push(op | (args.len() as u64) << 16);
        self.words.extend_from_slice(args);
        if self.words.len() >= CHUNK {
            self.hand_over();
        }
    }

    /// [`Self::put`] of some words and then the bytes of some things.
    fn put_with(&mut self, op: u64, args: &[u64], blobs: &[&[u8]]) {
        if self.closed || self.recording.is_none() {
            return;
        }
        let at = self.words.len();
        self.words.push(0);
        self.words.extend_from_slice(args);
        for blob in blobs {
            let from = self.words.len();
            self.words.resize(from + blob.len().div_ceil(8), 0);
            // SAFETY: the words just made hold the bytes; plain data.
            unsafe {
                std::ptr::copy_nonoverlapping(blob.as_ptr(), self.words.as_mut_ptr().add(from).cast(), blob.len())
            };
        }
        let len = (self.words.len() - at - 1) as u64;
        self.words[at] = op | len << 16;
        if self.words.len() >= CHUNK {
            self.hand_over();
        }
    }

    /// [`host_work`]: written down if a recording is open.
    fn host_work(&mut self, work: Work) -> bool {
        if self.closed || self.recording.is_none() {
            return false;
        }
        self.put(HOST_WORK, &[Box::into_raw(Box::new(work)) as u64]);
        true
    }

    fn hand_over(&mut self) {
        let Some(recording) = &self.recording else { return };
        if self.words.is_empty() {
            return;
        }
        let fresh = held(&WORDS).pop().unwrap_or_else(|| Vec::with_capacity(CHUNK + 256));
        let words = std::mem::replace(&mut self.words, fresh);
        CHUNKS.fetch_add(1, Relaxed);
        let schedule = {
            let mut inner = held(&recording.inner);
            inner.chunks.push_back(words);
            !std::mem::replace(&mut inner.scheduled, true)
        };
        if schedule {
            if spread_on() {
                recording.ready_since_ns.store(now_ns(), Relaxed);
            }
            held(&READY).push(recording.clone());
            WORK.notify_one();
        }
    }

    fn close(&mut self) {
        if self.closed {
            return;
        }
        self.put(CLOSE, &[]);
        self.closed = true;
        if spread_on() {
            if let Some(recording) = &self.recording {
                recording.title_closed_ns.compare_exchange(0, now_ns(), Relaxed, Relaxed).ok();
            }
        }
        self.hand_over();
    }
}

/// Streams' memory to use again.
static WORDS: Mutex<Vec<Vec<u64>>> = Mutex::new(Vec::new());
/// Recordings with words to translate: those of submitted lists first
/// (`VICTORY_LIST_URGENT`), then the others, each in the order they came.
static READY: Mutex<Ready> = Mutex::new(Ready { urgent: VecDeque::new(), other: VecDeque::new() });

struct Ready {
    urgent: VecDeque<Arc<Recording>>,
    other: VecDeque<Arc<Recording>>,
}

impl Ready {
    fn push(&mut self, recording: Arc<Recording>) {
        if recording.urgent.load(Relaxed) { &mut self.urgent } else { &mut self.other }.push_back(recording);
    }

    fn pop(&mut self) -> Option<Arc<Recording>> {
        self.urgent.pop_front().or_else(|| self.other.pop_front())
    }

    /// A submitted recording waiting among the others goes behind the
    /// submitted ones.
    fn hurry(&mut self, recording: &Arc<Recording>) {
        if let Some(i) = self.other.iter().position(|r| Arc::ptr_eq(r, recording)) {
            let r = self.other.remove(i).unwrap();
            self.urgent.push_back(r);
        }
    }
}

/// Whether the lists of a submission are translated before lists not
/// submitted yet (`VICTORY_LIST_URGENT=1`; may change with `VICTORY_AB`).
fn urgent_on() -> bool {
    static BIT: std::sync::LazyLock<Option<u32>> = std::sync::LazyLock::new(|| crate::ab::bit("VICTORY_LIST_URGENT"));
    static ON: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| crate::switch::on("VICTORY_LIST_URGENT"));
    BIT.map_or(*ON, crate::ab::on)
}
static WORK: Condvar = Condvar::new();
/// Lists of ours nobody uses, closed.
static BACKS: Mutex<Vec<usize>> = Mutex::new(Vec::new());
/// Since the last line of the log: streams handed over; calls translated and
/// the microseconds that took (all threads), recordings translated, and
/// recordings let go of in the middle.
static CHUNKS: AtomicU64 = AtomicU64::new(0);
static STATS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
/// `VICTORY_LIST_SPLIT=verify`, since the last line of the log: chunk ends
/// where the scanned state was checked against the translation's, and those
/// where it differed.
static SPLIT_CHECKS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// `VICTORY_LIST_SPLIT=verify`: every chunk end of every list checks the
/// state [`scan`] keeps against the translation's (slow; splits nothing).
fn split_verify() -> bool {
    static ON: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| std::env::var("VICTORY_LIST_SPLIT").is_ok_and(|v| v.trim() == "verify"));
    *ON
}

/// Why a list's backlog is not split (`VICTORY_LIST_SPLIT`): fewer calls
/// than are worth a host list of their own; waits or writes of memory
/// values (they cut a list where they stand); copies that read and mark
/// what the host wrote (the order of the lists decides); host work (it
/// binds on the list of its own accord); a reset after the backlog's start.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Refusal {
    Small,
    Values,
    Copies,
    HostWork,
    Reset,
}

/// `VICTORY_LIST_SPLIT`, since the last line of the log: closed backlogs
/// seen, those that would be split and into how many parts, and those
/// refused, by [`Refusal`].
static SPLIT_SEEN: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];

/// Where the parts after the first begin (chunk indices) if `backlog`, a
/// closed list's chunks not translated yet, is split into at most `parts`
/// parts of about as many calls each, none of them before `least` calls in
/// all; or why it is not.
fn split_points(backlog: &VecDeque<Vec<u64>>, least: usize, parts: usize) -> Result<Vec<usize>, Refusal> {
    let mut calls = Vec::with_capacity(backlog.len());
    let mut refused = None;
    let value = [Plain::WAIT_VALUE, Plain::WAIT_VALUE64, Plain::WRITE32, Plain::WRITE64].map(|p| p as u64);
    let copy = [Plain::COPY_RESOURCE as u64, Plain::COPY_RESOURCE_X as u64, COPY_TEXTURE];
    for (c, chunk) in backlog.iter().enumerate() {
        let (mut i, mut n) = (0, 0);
        while i < chunk.len() {
            let op = chunk[i] & 0xffff;
            i += 1 + (chunk[i] >> 16) as usize;
            n += 1;
            if refused.is_none() {
                refused = if value.contains(&op) {
                    Some(Refusal::Values)
                } else if copy.contains(&op) {
                    Some(Refusal::Copies)
                } else if op == HOST_WORK {
                    Some(Refusal::HostWork)
                } else if op == RESET && (c, n) != (0, 1) {
                    Some(Refusal::Reset)
                } else {
                    None
                };
            }
        }
        calls.push(n);
    }
    let total: usize = calls.iter().sum();
    if total < least || parts < 2 || backlog.len() < 2 {
        return Err(Refusal::Small);
    }
    if let Some(why) = refused {
        return Err(why);
    }
    let (mut points, mut sum) = (Vec::new(), 0);
    for (c, n) in calls.iter().enumerate().take(calls.len() - 1) {
        sum += n;
        if sum * parts >= total * (points.len() + 1) && points.len() + 1 < parts {
            points.push(c + 1);
        }
    }
    if points.is_empty() { Err(Refusal::Small) } else { Ok(points) }
}

/// The least calls a split backlog has, and the most parts it is split into
/// (`VICTORY_LIST_SPLIT_CALLS`, 600; `VICTORY_LIST_SPLIT_PARTS`, 4).
fn split_sizes() -> (usize, usize) {
    static SIZES: std::sync::LazyLock<(usize, usize)> = std::sync::LazyLock::new(|| {
        let number = |name: &str, or: usize| std::env::var(name).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(or);
        (number("VICTORY_LIST_SPLIT_CALLS", 600), number("VICTORY_LIST_SPLIT_PARTS", 4).clamp(1, 16))
    });
    *SIZES
}

/// Whether the last call of `backlog` is the title's close.
fn ends_closed(backlog: &VecDeque<Vec<u64>>) -> bool {
    let Some(chunk) = backlog.back() else { return false };
    let (mut i, mut last) = (0, u64::MAX);
    while i < chunk.len() {
        last = chunk[i] & 0xffff;
        i += 1 + (chunk[i] >> 16) as usize;
    }
    last == CLOSE
}

/// `VICTORY_LANE_SPREAD`: per submission the Lane went on with, since the last
/// frame-rate line (see [`note_submission`]). The tail of a submission is how
/// long its last list's translation ran past the submission.
const SUB_N: usize = 0;
const TAIL_N: usize = 1;
const TAIL_SUM: usize = 2;
const TAIL_MAX: usize = 3;
const CRIT_CALLS: usize = 4;
const CRIT_BUSY: usize = 5;
const CRIT_BUSY_AFTER: usize = 6;
const CRIT_QUEUED_AFTER: usize = 7;
const CRIT_GAP: usize = 8;
const CRIT_AFTER_CLOSE: usize = 9;
const CRIT_BIGGEST: usize = 10;
static SPREAD: [AtomicU64; 11] = [const { AtomicU64::new(0) }; 11];
/// The tails in 0.1 ms bins (the last one takes the rest).
static TAIL_BINS: [AtomicU64; 512] = [const { AtomicU64::new(0) }; 512];

fn held<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// One recording of a title list: what was written of it and not translated
/// yet, and the list of ours it goes to.
pub(crate) struct Recording {
    kind: u32,
    inner: Mutex<Inner>,
    /// Translated to its end.
    done: AtomicBool,
    moved: Condvar,
    abandoned: AtomicBool,
    /// Submitted while `VICTORY_LIST_URGENT` was on: its words go first.
    urgent: AtomicBool,
    /// `VICTORY_LANE_SPREAD` (nanoseconds from [`now_ns`]; 0: not yet): when
    /// it last went to [`READY`], when the title closed it, when it was last
    /// submitted, and when its translation reached the end; what its chunks
    /// took (calls, nanoseconds), and of that time, and of its waits in
    /// [`READY`], what came after the title closed it.
    ready_since_ns: AtomicU64,
    title_closed_ns: AtomicU64,
    submitted_ns: AtomicU64,
    closed_ns: AtomicU64,
    calls: AtomicU64,
    busy_ns: AtomicU64,
    busy_after_close_ns: AtomicU64,
    queued_after_close_ns: AtomicU64,
    /// `VICTORY_LIST_SPLIT=verify`: the state its stream sets, as [`scan`]
    /// keeps it, checked against the translation's after every chunk.
    scanned: Mutex<Option<crate::draw::State>>,
}

#[derive(Default)]
struct Inner {
    chunks: VecDeque<Vec<u64>>,
    /// Streams translated (commands may name places in them until the end).
    kept: Vec<Vec<u64>>,
    /// It is among [`READY`] or being translated.
    scheduled: bool,
    /// The list of ours (0: none yet).
    back: usize,
    /// That list was closed by the stream.
    closed: bool,
    /// `VICTORY_LIST_SPLIT=verify`: whether its closed backlog was judged.
    split_judged: bool,
}

impl Recording {
    fn new(kind: u32) -> Self {
        Recording {
            kind,
            inner: Mutex::default(),
            done: AtomicBool::new(false),
            moved: Condvar::new(),
            abandoned: AtomicBool::new(false),
            urgent: AtomicBool::new(false),
            ready_since_ns: AtomicU64::new(0),
            title_closed_ns: AtomicU64::new(0),
            submitted_ns: AtomicU64::new(0),
            closed_ns: AtomicU64::new(0),
            calls: AtomicU64::new(0),
            busy_ns: AtomicU64::new(0),
            busy_after_close_ns: AtomicU64::new(0),
            queued_after_close_ns: AtomicU64::new(0),
            scanned: Mutex::new(None),
        }
    }

    /// `VICTORY_LIST_SPLIT=verify`: `chunk` was just translated on `back`;
    /// the state the stream has set so far, as [`scan`] keeps it, is checked
    /// against what the translation keeps.
    fn verify_scan(&self, back: This, chunk: &[u64]) {
        let mut scanned = held(&self.scanned);
        let scanned = scanned.get_or_insert_with(crate::draw::State::default);
        scan(scanned, chunk);
        // SAFETY: a list of ours, which only this thread translates now.
        let real = unsafe { &(*back.cast::<List>()).state };
        let differs = held(real).carried_differs(scanned);
        SPLIT_CHECKS[0].fetch_add(1, Relaxed);
        if let Some(field) = differs {
            if SPLIT_CHECKS[1].fetch_add(1, Relaxed) < 8 {
                tracing::warn!(field, "list split verify: the scanned state differs from the translation's");
            }
        }
    }

    pub(crate) fn done(&self) -> bool {
        self.done.load(Acquire)
    }

    /// Waits until it is translated.
    pub(crate) fn wait(&self) {
        let mut inner = held(&self.inner);
        while !self.done() {
            inner = self.moved.wait(inner).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// The list of ours it went to (null: it was never begun).
    pub(crate) fn back(&self) -> This {
        held(&self.inner).back as This
    }

    /// Translates what there is.
    fn run(&self) {
        loop {
            let (chunk, back) = {
                let mut inner = held(&self.inner);
                if split_verify() && !inner.split_judged && ends_closed(&inner.chunks) {
                    inner.split_judged = true;
                    let (least, parts) = split_sizes();
                    SPLIT_SEEN[0].fetch_add(1, Relaxed);
                    match split_points(&inner.chunks, least, parts) {
                        Ok(points) => {
                            SPLIT_SEEN[1].fetch_add(1, Relaxed);
                            SPLIT_SEEN[2].fetch_add(points.len() as u64 + 1, Relaxed);
                        }
                        Err(why) => _ = SPLIT_SEEN[3 + why as usize].fetch_add(1, Relaxed),
                    }
                }
                let Some(chunk) = inner.chunks.pop_front() else {
                    inner.scheduled = false;
                    return;
                };
                if inner.back == 0 {
                    inner.back = back_list(self.kind) as usize;
                }
                (chunk, inner.back as This)
            };
            let started = spread_on().then(now_ns);
            let began = std::time::Instant::now();
            let (calls, closed) = translate(back, &chunk, || self.abandoned.load(Acquire));
            STATS[0].fetch_add(calls, Relaxed);
            STATS[1].fetch_add(began.elapsed().as_micros() as u64, Relaxed);
            if let Some(started) = started {
                self.calls.fetch_add(calls, Relaxed);
                self.busy_ns.fetch_add(began.elapsed().as_nanos() as u64, Relaxed);
                self.busy_after_close_ns.fetch_add(past(started, now_ns(), self.title_closed_ns.load(Relaxed)), Relaxed);
            }
            if split_verify() && !self.abandoned.load(Acquire) {
                self.verify_scan(back, &chunk);
            }
            let mut inner = held(&self.inner);
            inner.kept.push(chunk);
            if closed {
                inner.closed = true;
                let kept = std::mem::take(&mut inner.kept);
                if spread_on() {
                    self.closed_ns.store(now_ns(), Relaxed);
                }
                self.done.store(true, Release);
                self.moved.notify_all();
                drop(inner);
                give_back(kept);
                STATS[2].fetch_add(1, Relaxed);
                crate::queue::line_moved();
            }
        }
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        let inner = self.inner.get_mut().unwrap_or_else(|e| e.into_inner());
        give_back(inner.chunks.drain(..).chain(std::mem::take(&mut inner.kept)).collect());
        if inner.back != 0 {
            if !inner.closed {
                // Left in the middle.
                STATS[3].fetch_add(1, Relaxed);
                super::close(inner.back as This);
            }
            held(&BACKS).push(inner.back);
        }
    }
}

fn give_back(streams: Vec<Vec<u64>>) {
    let mut words = held(&WORDS);
    for mut s in streams {
        if words.len() < 1024 && s.capacity() <= 16 * CHUNK {
            s.clear();
            words.push(s);
        }
    }
}

/// A list of ours, closed.
fn back_list(kind: u32) -> This {
    if let Some(back) = held(&BACKS).pop() {
        // SAFETY: a list of ours nobody uses.
        unsafe { (*(back as *mut List)).kind = kind };
        return back as This;
    }
    let list: This = Box::into_raw(super::boxed(kind, std::ptr::null(), false)).cast_const().cast();
    super::close(list);
    list
}

fn start() {
    let threads = std::env::var("VICTORY_THIN_THREADS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(8usize).clamp(1, 32);
    for i in 0..threads {
        let worker = move || {
            let _asker = crate::watch::asker(crate::watch::Asker::List);
            crate::cores::keep_many_on_fast_cores("victory-list");
            crate::queue::no_drain_here();
            loop {
                let recording = {
                    let mut ready = held(&READY);
                    loop {
                        match ready.pop() {
                            Some(r) => break r,
                            None => ready = WORK.wait(ready).unwrap_or_else(|e| e.into_inner()),
                        }
                    }
                };
                if spread_on() {
                    let since = recording.ready_since_ns.swap(0, Relaxed);
                    if since != 0 {
                        recording.queued_after_close_ns.fetch_add(past(since, now_ns(), recording.title_closed_ns.load(Relaxed)), Relaxed);
                    }
                }
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| recording.run())).is_err() {
                    crate::host::fail(format_args!("a thread that translates lists panicked"));
                }
            }
        };
        if let Err(e) = std::thread::Builder::new().name(format!("victory-list-{i}")).spawn(worker) {
            tracing::warn!(error = %e, "a thread less to translate lists");
        }
    }
    tracing::info!(threads, "list calls are written down and translated by threads of ours (VICTORY_THIN=1)");
}

/// The recordings of submitted lists, in order (one that was not begun is left
/// out).
pub(crate) fn submitted(lists: &[This]) -> Arc<[Arc<Recording>]> {
    let urgent = urgent_on();
    let recordings: Arc<[Arc<Recording>]> = lists
        .iter()
        .filter(|l| !l.is_null())
        .filter_map(|&l| {
            // SAFETY: the title passes its lists, which nobody records into now.
            let front = unsafe { &mut (*l.cast_mut().cast::<List>()).thin };
            if urgent {
                if let Some(r) = &front.recording {
                    r.urgent.store(true, Relaxed);
                }
            }
            front.close();
            front.submitted = true;
            let recording = front.recording.clone();
            if spread_on() {
                if let Some(r) = &recording {
                    r.submitted_ns.store(now_ns(), Relaxed);
                }
            }
            recording
        })
        .collect();
    if urgent {
        let mut ready = held(&READY);
        recordings.iter().for_each(|r| ready.hurry(r));
    }
    recordings
}

/// For the frame-rate line.
pub(crate) fn line(frames: f64) {
    if !wanted() || !on() {
        return;
    }
    let s: Vec<f64> = STATS.iter().map(|s| s.swap(0, Relaxed) as f64 / frames).collect();
    tracing::info!(
        "list calls translated by threads of ours per frame (VICTORY_THIN): {:.0} in {:.1} ms (all threads), {:.1} lists, {:.1} pieces; left in the middle {:.2}",
        s[0],
        s[1] / 1000.0,
        s[2],
        CHUNKS.swap(0, Relaxed) as f64 / frames,
        s[3]
    );
    if split_verify() {
        let [checked, differing] = SPLIT_CHECKS.each_ref().map(|c| c.swap(0, Relaxed));
        let s = SPLIT_SEEN.each_ref().map(|c| c.swap(0, Relaxed) as f64 / frames);
        tracing::info!(
            "list split verify (VICTORY_LIST_SPLIT=verify): {checked} chunk ends checked, {differing} differing; closed backlogs a frame {:.1}: would split {:.1} into {:.1} parts; not: small {:.1}, value waits/writes {:.1}, copies {:.1}, host work {:.1}, reset {:.1}",
            s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]
        );
    }
}

/// Nanoseconds since the first call, plus one (0 means not yet).
fn now_ns() -> u64 {
    static EPOCH: std::sync::LazyLock<std::time::Instant> = std::sync::LazyLock::new(std::time::Instant::now);
    EPOCH.elapsed().as_nanos() as u64 + 1
}

/// Whether the lists' times are kept (`VICTORY_LANE_SPREAD=1`, off by default).
fn spread_on() -> bool {
    static ON: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| crate::switch::on("VICTORY_LANE_SPREAD"));
    *ON
}

/// The part of `start..end` after `from` (0: `from` not yet, so none).
fn past(start: u64, end: u64, from: u64) -> u64 {
    if from == 0 { 0 } else { end.saturating_sub(start.max(from)) }
}

/// Called when the Lane goes on with a submission (`Job::unfold`): its tail,
/// how long the translation of its lists ran past the submission (lists
/// translated before, or submitted again long after their recording, have
/// none), and for the list that ended last: its calls and translation time,
/// what of that time and of its waits for a thread came after the title
/// closed it, the title's close-to-submit gap, its whole time from the
/// title's close to the end, and whether it was the submission's biggest.
pub(crate) fn note_submission(recordings: &[Arc<Recording>]) {
    if !spread_on() {
        return;
    }
    SPREAD[SUB_N].fetch_add(1, Relaxed);
    let tail = |r: &Arc<Recording>| r.closed_ns.load(Relaxed).saturating_sub(r.submitted_ns.load(Relaxed));
    let Some(last) = recordings.iter().max_by_key(|r| tail(r)) else {
        return;
    };
    let t = tail(last);
    if t == 0 {
        return;
    }
    let title_closed = last.title_closed_ns.load(Relaxed);
    let biggest = recordings.iter().all(|r| r.busy_ns.load(Relaxed) <= last.busy_ns.load(Relaxed));
    SPREAD[TAIL_N].fetch_add(1, Relaxed);
    SPREAD[TAIL_SUM].fetch_add(t, Relaxed);
    SPREAD[TAIL_MAX].fetch_max(t, Relaxed);
    SPREAD[CRIT_CALLS].fetch_add(last.calls.load(Relaxed), Relaxed);
    SPREAD[CRIT_BUSY].fetch_add(last.busy_ns.load(Relaxed), Relaxed);
    SPREAD[CRIT_BUSY_AFTER].fetch_add(last.busy_after_close_ns.load(Relaxed), Relaxed);
    SPREAD[CRIT_QUEUED_AFTER].fetch_add(last.queued_after_close_ns.load(Relaxed), Relaxed);
    SPREAD[CRIT_GAP].fetch_add(last.submitted_ns.load(Relaxed).saturating_sub(title_closed), Relaxed);
    SPREAD[CRIT_AFTER_CLOSE].fetch_add(past(0, last.closed_ns.load(Relaxed), title_closed), Relaxed);
    SPREAD[CRIT_BIGGEST].fetch_add(biggest as u64, Relaxed);
    TAIL_BINS[((t / 100_000) as usize).min(TAIL_BINS.len() - 1)].fetch_add(1, Relaxed);
}

/// The frame-rate line's part for [`note_submission`] (`VICTORY_LANE_SPREAD`).
pub(crate) fn spread_line(frames: f64) {
    if !spread_on() {
        return;
    }
    let s: Vec<u64> = SPREAD.iter().map(|v| v.swap(0, Relaxed)).collect();
    let bins: Vec<u64> = TAIL_BINS.iter().map(|v| v.swap(0, Relaxed)).collect();
    let n = s[TAIL_N];
    if n == 0 {
        return;
    }
    let mean_ms = |i: usize| s[i] as f64 / n as f64 / 1e6;
    let bin_at = |q: u64| {
        let mut seen = 0;
        bins.iter().position(|&c| {
            seen += c;
            seen * 100 >= n * q
        })
        .unwrap_or(0) as f64
            / 10.0
    };
    tracing::info!(
        "lists past their submission (VICTORY_LANE_SPREAD): {:.1} of {:.1} submissions a frame, {:.2} ms a frame in all; a tail: median {:.1} ms, p90 {:.1}, max {:.2}; its last list: {:.0} calls, {:.2} ms translating ({:.2} of it after the title closed it), {:.2} ms waiting for a thread after the close, {:.2} ms from the close to the submission, {:.2} ms from the close to its end; the biggest of its submission {:.0} %",
        n as f64 / frames,
        s[SUB_N] as f64 / frames,
        s[TAIL_SUM] as f64 / 1e6 / frames,
        bin_at(50),
        bin_at(90),
        s[TAIL_MAX] as f64 / 1e6,
        s[CRIT_CALLS] as f64 / n as f64,
        mean_ms(CRIT_BUSY),
        mean_ms(CRIT_BUSY_AFTER),
        mean_ms(CRIT_QUEUED_AFTER),
        mean_ms(CRIT_GAP),
        mean_ms(CRIT_AFTER_CLOSE),
        s[CRIT_BIGGEST] as f64 * 100.0 / n as f64
    );
}

#[inline]
fn front<'a>(this: This) -> &'a mut Front {
    // SAFETY: the title passes one of our lists; a list is recorded by one
    // thread at a time.
    unsafe { &mut (*this.cast_mut().cast::<List>()).thin }
}

/// An argument as a word.
trait Word: Copy {
    fn word(self) -> u64;
    fn unword(w: u64) -> Self;
}
macro_rules! words {
    ($($t:ty),*) => { $(impl Word for $t {
        #[inline]
        fn word(self) -> u64 { self as u64 }
        #[inline]
        fn unword(w: u64) -> Self { w as $t }
    })* };
}
words!(u8, u32, i32, u64, This);
impl Word for f32 {
    #[inline]
    fn word(self) -> u64 {
        u64::from(self.to_bits())
    }
    #[inline]
    fn unword(w: u64) -> Self {
        f32::from_bits(w as u32)
    }
}

/// The methods whose arguments are all plain values: the one the title calls,
/// and the call made of it later.
macro_rules! plain {
    ($($op:ident $name:ident = $was:path, ($($a:ident: $t:ty),*);)*) => {
        #[allow(clippy::upper_case_acronyms, non_camel_case_types)]
        #[repr(u64)]
        enum Plain { $($op),* , END }
        $(extern "system" fn $name(this: This $(, $a: $t)*) {
            front(this).put(Plain::$op as u64, &[$(Word::word($a)),*]);
        })*
        /// Whether `op` was one of them; done on `list`.
        #[inline]
        fn run_plain(op: u64, list: This, w: &[u64]) -> bool {
            match op {
                $(n if n == Plain::$op as u64 => {
                    let mut words = w.iter();
                    $(let $a: $t = Word::unword(words.next().copied().unwrap_or(0));)*
                    let _ = words;
                    $was(list $(, $a)*);
                })*
                _ => return false,
            }
            true
        }
    };
}

plain! {
    TOPOLOGY topology = state::topology, (v: u32);
    STENCIL_REF stencil_ref = state::stencil_ref, (v: u32);
    DEPTH_BOUNDS depth_bounds = state::depth_bounds, (min: f32, max: f32);
    COMPUTE_TABLE compute_table = state::compute_table, (slot: u32, handle: u64);
    GRAPHICS_TABLE graphics_table = state::graphics_table, (slot: u32, handle: u64);
    COMPUTE_CONSTANT compute_constant = state::compute_constant, (slot: u32, value: u32, offset: u32);
    GRAPHICS_CONSTANT graphics_constant = state::graphics_constant, (slot: u32, value: u32, offset: u32);
    COMPUTE_VIEW compute_view = state::compute_view, (slot: u32, address: u64);
    GRAPHICS_VIEW graphics_view = state::graphics_view, (slot: u32, address: u64);
    SET_PIPELINE set_pipeline = super::set_pipeline, (pipeline: This);
    DRAW draw = state::draw, (vertices: u32, instances: u32, first: u32, first_instance: u32);
    DRAW_INDEXED draw_indexed = state::draw_indexed, (indices: u32, instances: u32, first: u32, base: i32, first_instance: u32);
    DISPATCH dispatch = state::dispatch, (x: u32, y: u32, z: u32);
    DISPATCH_X dispatch_x = super::dispatch_x, (x: u32, y: u32, z: u32, flags: u32);
    DISPATCH_MESH dispatch_mesh = state::dispatch_mesh, (x: u32, y: u32, z: u32);
    DISPATCH_MESH_X dispatch_mesh_x = state::dispatch_mesh_x, (x: u32, flags: u64, indirect: u64, payload: u64);
    COPY_BUFFER copy_buffer_region = super::copy_buffer_region, (dst: This, dst_offset: u64, src: This, src_offset: u64, len: u64);
    COPY_RESOURCE copy_resource = super::copy_resource, (dst: This, src: This);
    COPY_RESOURCE_X copy_resource_x = super::copy_resource_x, (dst: This, src: This, flags: u32);
    COPY_MEMORY copy_memory = super::copy_memory, (dst: u64, src: u64, len: u64, flags: u32);
    RESOLVE resolve = super::resolve, (dst: This, dst_sub: u32, src: This, src_sub: u32, format: u32);
    RESOLVE_QUERIES resolve_queries = super::resolve_queries, (heap: This, kind: u32, first: u32, count: u32, buffer: This, offset: u64);
    EXECUTE_INDIRECT execute_indirect = super::execute_indirect, (signature: This, max: u32, arguments: This, offset: u64, count: This, count_offset: u64);
    WRITE32 write32 = super::write32, (address: u64, value: u32, flush: u32, flags: u32);
    WRITE64 write64 = super::write64, (address: u64, value: u64, flush: u32, flags: u32);
    WAIT_VALUE wait_value = super::wait_value, (address: u64, comparison: u32, reference: u64);
    WAIT_VALUE64 wait_value64 = super::wait_value64, (address: u64, comparison: u32, reference: u64);
    SYNC sync = super::sync, (flags: u32, control: u32, address: u64, size: u64);
}

const fn after(n: u64) -> u64 {
    Plain::END as u64 + n
}
const RESET: u64 = after(0);
const CLOSE: u64 = after(1);
const UPLOAD: u64 = after(2);
const BARRIER: u64 = after(3);
const BARRIER_GROUPS: u64 = after(4);
const VIEWPORTS: u64 = after(5);
const SCISSORS: u64 = after(6);
const BLEND_FACTOR: u64 = after(7);
const HEAPS: u64 = after(8);
const COMPUTE_CONSTANTS: u64 = after(9);
const GRAPHICS_CONSTANTS: u64 = after(10);
const INDEX_BUFFER: u64 = after(11);
const VERTEX_BUFFERS: u64 = after(12);
const TARGETS: u64 = after(13);
const CLEAR_RTV: u64 = after(14);
const CLEAR_DSV: u64 = after(15);
const COPY_TEXTURE: u64 = after(16);
/// Host work the title asked of a thin list (the upscaler): made on the
/// list of ours that replays the stream, which has a host list.
const HOST_WORK: u64 = after(17);

/// What runs on the replaying list.
pub(crate) type Work = Box<dyn FnOnce(This) + Send>;

/// Writes `work` into the stream of thin title list `this`; false if the
/// list is not one being recorded thin (it has a host list of its own, or
/// nothing is recorded on it).
pub(crate) fn host_work(this: This, work: Work) -> bool {
    if this.is_null() {
        return false;
    }
    front(this).host_work(work)
}

/// The bytes of `count` things at `items` (none if null).
fn bytes_of<'a, T>(items: *const T, count: usize) -> &'a [u8] {
    if items.is_null() || count == 0 {
        return &[];
    }
    // SAFETY: the title passes `count` items.
    unsafe { std::slice::from_raw_parts(items.cast(), count * size_of::<T>()) }
}

/// Where the things are in a stream (null for none).
fn at<T>(w: &[u64], from: usize, count: usize) -> *const T {
    if count == 0 || from >= w.len() { std::ptr::null() } else { w[from..].as_ptr().cast() }
}

/// [`at`] where an empty array is not null.
fn at_or<T>(w: &[u64], from: usize) -> *const T {
    // SAFETY: at most one past the end.
    unsafe { w.as_ptr().add(from.min(w.len())).cast() }
}

/// A view's record as it is now (zeros for no view), so that its slot may be
/// written again: the copy stands for the handle.
fn record(handle: u64) -> [u64; RECORD] {
    let mut words = [0u64; RECORD];
    if handle != 0 {
        // SAFETY: a descriptor slot the title passes (they are larger).
        unsafe {
            std::ptr::copy_nonoverlapping(handle as *const u8, words.as_mut_ptr().cast(), size_of::<RtvRecord>())
        };
    }
    words
}
const RECORD: usize = size_of::<RtvRecord>().div_ceil(8);

extern "system" fn list_close(this: This) -> HRESULT {
    front(this).close();
    S_OK
}
extern "system" fn list_reset(this: This, allocator: This, pipeline: This) -> HRESULT {
    if allocator.is_null() {
        return E_INVALIDARG;
    }
    // SAFETY: the title passes one of our lists.
    let kind = unsafe { (*this.cast::<List>()).kind };
    front(this).begin(kind, pipeline);
    S_OK
}
extern "system" fn list_reset_x(this: This, allocator: This, pipeline: This, _flags: u32) -> HRESULT {
    list_reset(this, allocator, pipeline)
}
extern "system" fn allocate_upload(this: This, size: u64, alignment: u64) -> *mut u8 {
    let align = usize::try_from(alignment).unwrap_or(0).max(16);
    let Some(len) = usize::try_from(size).ok().and_then(|s| s.checked_add(align)) else {
        return std::ptr::null_mut();
    };
    if this.is_null() || !align.is_power_of_two() {
        return std::ptr::null_mut();
    }
    let front = front(this);
    if front.closed || front.recording.is_none() {
        return std::ptr::null_mut();
    }
    let Some(mut block) = Upload::new(len) else {
        return std::ptr::null_mut();
    };
    let start = block.start();
    // SAFETY: the offset is below `align`, so `size` bytes fit after it.
    let place = unsafe { start.add(start.align_offset(align)) };
    front.put(UPLOAD, &[Box::into_raw(Box::new(block)) as u64]);
    place
}
extern "system" fn barrier(this: This, count: u32, barriers: *const Barrier) -> u32 {
    if !barriers.is_null() {
        front(this).put_with(BARRIER, &[u64::from(count)], &[bytes_of(barriers, count as usize)]);
    }
    0
}
extern "system" fn barrier_groups(this: This, count: u32, _groups: *const u8) {
    front(this).put(BARRIER_GROUPS, &[u64::from(count)]);
}
extern "system" fn viewports(this: This, count: u32, items: *const D3D12_VIEWPORT) {
    let count = if items.is_null() { 0 } else { count };
    front(this).put_with(VIEWPORTS, &[u64::from(count)], &[bytes_of(items, count as usize)]);
}
extern "system" fn scissors(this: This, count: u32, items: *const RECT) {
    let count = if items.is_null() { 0 } else { count };
    front(this).put_with(SCISSORS, &[u64::from(count)], &[bytes_of(items, count as usize)]);
}
extern "system" fn blend_factor(this: This, factor: *const [f32; 4]) {
    let given = !factor.is_null();
    front(this).put_with(BLEND_FACTOR, &[u64::from(given)], &[bytes_of(factor, usize::from(given))]);
}
extern "system" fn heaps(this: This, count: u32, items: *const This) {
    let count = if items.is_null() { 0 } else { count };
    front(this).put_with(HEAPS, &[u64::from(count)], &[bytes_of(items, count as usize)]);
}
fn constants(this: This, op: u64, slot: u32, count: u32, values: *const u32, offset: u32) {
    let count = if values.is_null() { 0 } else { count };
    front(this).put_with(
        op,
        &[u64::from(slot) | u64::from(offset) << 32, u64::from(count)],
        &[bytes_of(values, count as usize)],
    );
}
extern "system" fn compute_constants(this: This, slot: u32, count: u32, values: *const u32, offset: u32) {
    constants(this, COMPUTE_CONSTANTS, slot, count, values, offset);
}
extern "system" fn graphics_constants(this: This, slot: u32, count: u32, values: *const u32, offset: u32) {
    constants(this, GRAPHICS_CONSTANTS, slot, count, values, offset);
}
extern "system" fn index_buffer(this: This, view: *const IndexView) {
    let given = !view.is_null();
    front(this).put_with(INDEX_BUFFER, &[u64::from(given)], &[bytes_of(view, usize::from(given))]);
}
extern "system" fn vertex_buffers(this: This, start: u32, count: u32, views: *const VertexView) {
    let given = !views.is_null();
    front(this).put_with(
        VERTEX_BUFFERS,
        &[u64::from(start) | u64::from(count) << 32, u64::from(given)],
        &[bytes_of(views, count as usize)],
    );
}
extern "system" fn targets(this: This, count: u32, handles: *const u64, one_range: i32, depth: *const u64) {
    let count = if handles.is_null() { 0 } else { (count as usize).min(8) };
    // SAFETY: the title passes a handle or null.
    let depth = unsafe { depth.as_ref() }.copied().unwrap_or(0);
    let mut records = [0u64; RECORD * 9];
    let mut present = 0u64;
    for i in 0..count {
        // SAFETY: the title passes `count` handles, or the first of a range
        // of views of 128 bytes.
        let handle = unsafe { if one_range != 0 { *handles + 128 * i as u64 } else { *handles.add(i) } };
        present |= u64::from(handle != 0) << i;
        records[i * RECORD..(i + 1) * RECORD].copy_from_slice(&record(handle));
    }
    records[count * RECORD..(count + 1) * RECORD].copy_from_slice(&record(depth));
    let records = &records[..(count + 1) * RECORD];
    front(this).put_with(
        TARGETS,
        &[count as u64, present, u64::from(depth != 0)],
        &[bytes_of(records.as_ptr(), records.len())],
    );
}
extern "system" fn clear_rtv(this: This, handle: u64, color: *const [f32; 4], count: u32, rects: *const Rect) {
    if handle == 0 || color.is_null() {
        return;
    }
    let count = if rects.is_null() { 0 } else { count };
    let view = record(handle);
    front(this).put_with(
        CLEAR_RTV,
        &[u64::from(count)],
        &[bytes_of(view.as_ptr(), RECORD), bytes_of(color, 1), bytes_of(rects, count as usize)],
    );
}
extern "system" fn clear_dsv(
    this: This,
    handle: u64,
    flags: u32,
    depth: f32,
    stencil: u8,
    count: u32,
    rects: *const Rect,
) {
    if handle == 0 {
        return;
    }
    let count = if rects.is_null() { 0 } else { count };
    let view = record(handle);
    front(this).put_with(
        CLEAR_DSV,
        &[u64::from(count), u64::from(flags) | u64::from(stencil) << 32, Word::word(depth)],
        &[bytes_of(view.as_ptr(), RECORD), bytes_of(rects, count as usize)],
    );
}
extern "system" fn copy_texture_region(
    this: This,
    dst: *const CopyLocation,
    x: u32,
    y: u32,
    z: u32,
    src: *const CopyLocation,
    source_box: *const [u32; 6],
) {
    if dst.is_null() || src.is_null() {
        return;
    }
    let boxed = !source_box.is_null();
    front(this).put_with(
        COPY_TEXTURE,
        &[u64::from(x) | u64::from(y) << 32, u64::from(z) | u64::from(boxed) << 32],
        &[bytes_of(dst, 1), bytes_of(src, 1), bytes_of(source_box, usize::from(boxed))],
    );
}
#[allow(clippy::too_many_arguments)] // the method's own arguments
extern "system" fn copy_texture_region_x(
    this: This,
    dst: *const CopyLocation,
    x: u32,
    y: u32,
    z: u32,
    src: *const CopyLocation,
    source_box: *const [u32; 6],
    _flags: u32,
) {
    copy_texture_region(this, dst, x, y, z, src, source_box);
}

/// Makes the calls of a stream on `list`: how many, and whether the last one
/// closed it. Once `left` says so only what must not be lost is done.
fn translate(list: This, stream: &[u64], left: impl Fn() -> bool) -> (u64, bool) {
    let (mut i, mut calls, mut closed) = (0, 0, false);
    let mut skip = left();
    while i < stream.len() {
        let (op, len) = (stream[i] & 0xffff, (stream[i] >> 16) as usize);
        let w = &stream[i + 1..i + 1 + len];
        i += 1 + len;
        calls += 1;
        if calls % 64 == 0 {
            skip = left();
        }
        if op == UPLOAD {
            // SAFETY: made by `allocate_upload`, named once.
            let block = *unsafe { Box::from_raw(w[0] as *mut Upload) };
            // SAFETY: a list of ours.
            let uploads = unsafe { &(*list.cast::<List>()).uploads };
            held(uploads).push(block);
            continue;
        }
        if op == HOST_WORK {
            // SAFETY: made by `Front::host_work`, named once.
            let work = *unsafe { Box::from_raw(w[0] as *mut Work) };
            if !skip {
                work(list);
            }
            continue;
        }
        if skip && op != CLOSE && op != RESET {
            continue;
        }
        if run_plain(op, list, w) {
            continue;
        }
        let n = w.first().map_or(0, |&n| n as usize);
        match op {
            RESET => {
                // (Only whether there is an allocator is looked at.)
                let allocator: This = std::ptr::NonNull::<u64>::dangling().as_ptr().cast_const().cast();
                super::reset(list, allocator, w[0] as This);
            }
            CLOSE => {
                super::close(list);
                closed = true;
            }
            BARRIER => {
                super::barrier(list, n as u32, at_or(w, 1));
            }
            BARRIER_GROUPS => super::barrier_groups(list, n as u32, std::ptr::null()),
            VIEWPORTS => state::viewports(list, n as u32, at(w, 1, n)),
            SCISSORS => state::scissors(list, n as u32, at(w, 1, n)),
            BLEND_FACTOR => state::blend_factor(list, at(w, 1, n)),
            HEAPS => state::heaps(list, n as u32, at(w, 1, n)),
            COMPUTE_CONSTANTS => {
                state::compute_constants(list, w[0] as u32, w[1] as u32, at(w, 2, w[1] as usize), (w[0] >> 32) as u32)
            }
            GRAPHICS_CONSTANTS => {
                state::graphics_constants(list, w[0] as u32, w[1] as u32, at(w, 2, w[1] as usize), (w[0] >> 32) as u32)
            }
            INDEX_BUFFER => state::index_buffer(list, at(w, 1, n)),
            VERTEX_BUFFERS => {
                let views = if w[1] != 0 { at_or(w, 2) } else { std::ptr::null() };
                state::vertex_buffers(list, w[0] as u32, (w[0] >> 32) as u32, views);
            }
            TARGETS => {
                let mut handles = [0u64; 8];
                let place = |k: usize| w[3 + k * RECORD..].as_ptr() as u64;
                for (k, h) in handles.iter_mut().enumerate().take(n) {
                    if w[1] >> k & 1 != 0 {
                        *h = place(k);
                    }
                }
                let depth = if w[2] != 0 { place(n) } else { 0 };
                state::targets(list, n as u32, handles.as_ptr(), 0, &depth);
            }
            CLEAR_RTV => {
                super::clear_rtv(
                    list,
                    w[1..].as_ptr() as u64,
                    at_or(w, 1 + RECORD),
                    n as u32,
                    at(w, 1 + RECORD + 2, n),
                );
            }
            CLEAR_DSV => {
                super::clear_dsv(
                    list,
                    w[3..].as_ptr() as u64,
                    w[1] as u32,
                    Word::unword(w[2]),
                    (w[1] >> 32) as u8,
                    n as u32,
                    at(w, 3 + RECORD, n),
                );
            }
            COPY_TEXTURE => {
                let step = size_of::<CopyLocation>().div_ceil(8);
                let boxed = (w[1] >> 32) as usize;
                super::copy_texture_region(
                    list,
                    at_or(w, 2),
                    w[0] as u32,
                    (w[0] >> 32) as u32,
                    w[1] as u32,
                    at_or(w, 2 + step),
                    at(w, 2 + 2 * step, boxed),
                );
            }
            _ => {}
        }
    }
    (calls, closed)
}

/// `count` things at `items` (none if null).
fn items<'a, T>(items: *const T, count: usize) -> &'a [T] {
    if items.is_null() || count == 0 {
        return &[];
    }
    // SAFETY: a stream holds `count` of them there.
    unsafe { std::slice::from_raw_parts(items, count) }
}

/// What the calls of `stream` set, kept in `state` without a host list, as
/// [`translate`]'s calls keep it: the state a part of the list that starts
/// after them begins with (`VICTORY_LIST_SPLIT`). Calls that set nothing
/// are passed over.
fn scan(state: &mut crate::draw::State, stream: &[u64]) {
    let mut i = 0;
    while i < stream.len() {
        let (op, len) = (stream[i] & 0xffff, (stream[i] >> 16) as usize);
        let w = &stream[i + 1..(i + 1 + len).min(stream.len())];
        i += 1 + len;
        let word = |k: usize| w.get(k).copied().unwrap_or(0);
        let n = word(0) as usize;
        let is = |p: Plain| op == p as u64;
        if is(Plain::TOPOLOGY) {
            state.note_topology(word(0) as u32);
        } else if is(Plain::STENCIL_REF) {
            state.note_stencil_ref(word(0) as u32);
        } else if is(Plain::DEPTH_BOUNDS) {
            state.note_depth_bounds(f32::unword(word(0)), f32::unword(word(1)));
        } else if is(Plain::COMPUTE_TABLE) || is(Plain::GRAPHICS_TABLE) {
            state.set_table(is(Plain::COMPUTE_TABLE), word(0) as u32, word(1));
        } else if is(Plain::COMPUTE_CONSTANT) || is(Plain::GRAPHICS_CONSTANT) {
            state.set_constants(is(Plain::COMPUTE_CONSTANT), word(0) as u32, &[word(1) as u32], word(2) as u32);
        } else if is(Plain::COMPUTE_VIEW) || is(Plain::GRAPHICS_VIEW) {
            state.set_view(is(Plain::COMPUTE_VIEW), word(0) as u32, word(1));
        } else if is(Plain::SET_PIPELINE) {
            state.set_pipeline(word(0) as This);
        } else {
            match op {
                RESET => state.reset(word(0) as This),
                VIEWPORTS => state.note_viewports(items(at(w, 1, n), n)),
                SCISSORS => state.note_scissors(items(at(w, 1, n), n)),
                // SAFETY: four floats in the stream, or null.
                BLEND_FACTOR => state.note_blend_factor(unsafe { at::<[f32; 4]>(w, 1, n).as_ref() }),
                HEAPS => state.set_heaps(items(at(w, 1, n), n)),
                COMPUTE_CONSTANTS | GRAPHICS_CONSTANTS => {
                    let count = word(1) as usize;
                    state.set_constants(op == COMPUTE_CONSTANTS, word(0) as u32, items(at(w, 2, count), count), (word(0) >> 32) as u32);
                }
                // SAFETY: a view in the stream, or null.
                INDEX_BUFFER => state.set_index_buffer(unsafe { at::<IndexView>(w, 1, n).as_ref() }),
                VERTEX_BUFFERS => {
                    let (start, count) = (word(0) as u32, (word(0) >> 32) as u32);
                    if word(1) != 0 {
                        state.set_vertex_buffers(start, items(at_or::<VertexView>(w, 2), count as usize));
                    } else {
                        state.clear_vertex_buffers(start, count);
                    }
                }
                TARGETS => {
                    let mut handles = [0u64; 8];
                    let place = |k: usize| w[3 + k * RECORD..].as_ptr() as u64;
                    for (k, h) in handles.iter_mut().enumerate().take(n) {
                        if word(1) >> k & 1 != 0 {
                            *h = place(k);
                        }
                    }
                    let depth = if word(2) != 0 { place(n) } else { 0 };
                    state.note_targets(&handles[..n.min(8)], depth);
                }
                _ => {}
            }
        }
    }
}

/// The table of a list whose calls are written down: that of the others with
/// the methods that record replaced (slots as in [`super::METHODS`]).
pub(super) const fn table(newer: bool) -> [*const (); 160] {
    let mut f = super::list_table(newer);
    let mut i = 0;
    while i < MINE.len() {
        let (slot, method) = MINE[i];
        f[if newer { newer_slot(slot) } else { slot }] = method;
        i += 1;
    }
    if newer {
        f[146] = barrier_groups as *const ();
        f[148] = allocate_upload as *const ();
    }
    f
}

const MINE: [(usize, *const ()); 50] = [
    (9, list_close as *const ()),
    (10, list_reset as *const ()),
    (12, draw as *const ()),
    (13, draw_indexed as *const ()),
    (14, dispatch as *const ()),
    (15, copy_buffer_region as *const ()),
    (16, copy_texture_region as *const ()),
    (17, copy_resource as *const ()),
    (19, resolve as *const ()),
    (20, topology as *const ()),
    (21, viewports as *const ()),
    (22, scissors as *const ()),
    (23, blend_factor as *const ()),
    (24, stencil_ref as *const ()),
    (25, set_pipeline as *const ()),
    (26, barrier as *const ()),
    (30, resolve_queries as *const ()),
    (32, heaps as *const ()),
    (35, compute_table as *const ()),
    (36, graphics_table as *const ()),
    (37, compute_constant as *const ()),
    (38, graphics_constant as *const ()),
    (39, compute_constants as *const ()),
    (40, graphics_constants as *const ()),
    (41, compute_view as *const ()),
    (42, graphics_view as *const ()),
    (43, compute_view as *const ()),
    (44, graphics_view as *const ()),
    (45, compute_view as *const ()),
    (46, graphics_view as *const ()),
    (47, index_buffer as *const ()),
    (48, vertex_buffers as *const ()),
    (50, targets as *const ()),
    (51, clear_dsv as *const ()),
    (52, clear_rtv as *const ()),
    (59, execute_indirect as *const ()),
    (60, copy_memory as *const ()),
    (68, depth_bounds as *const ()),
    (69, write32 as *const ()),
    (70, write64 as *const ()),
    (71, wait_value as *const ()),
    (72, wait_value64 as *const ()),
    (78, dispatch_x as *const ()),
    (83, copy_texture_region_x as *const ()),
    (84, copy_resource_x as *const ()),
    (98, dispatch_mesh_x as *const ()),
    (127, dispatch_mesh as *const ()),
    (129, sync as *const ()),
    (130, sync as *const ()),
    (137, list_reset_x as *const ()),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Every method of the tables that records is written down too: what is
    /// left in both tables alike records nothing.
    #[test]
    fn every_recording_method_is_written_down() {
        const NOTHING: [usize; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 28, 29, 33, 34, 73, 99, 124];
        let mine: Vec<usize> = MINE.iter().map(|m| m.0).collect();
        for (slot, _) in METHODS.iter().chain(MORE_METHODS.iter()) {
            assert!(mine.contains(slot) != NOTHING.contains(slot), "slot {slot}");
        }
        for &slot in &mine {
            assert!(
                METHODS.iter().chain(MORE_METHODS.iter()).any(|m| m.0 == slot),
                "slot {slot} is written down and not there"
            );
        }
    }

    /// Arguments come out of a stream as they went in.
    #[test]
    fn a_stream_gives_back_what_was_written() {
        let mut f = Front::default();
        f.recording = Some(Arc::new(Recording::new(0)));
        f.put(Plain::DRAW_INDEXED as u64, &[3, 1, 0, Word::word(-7i32), 5]);
        let viewport = [1.0f32, 2.0, 3.0, 4.0, 0.0, 1.0];
        f.put_with(VIEWPORTS, &[1], &[bytes_of(viewport.as_ptr(), 6)]);
        f.put_with(COMPUTE_CONSTANTS, &[4 | 2 << 32, 3], &[bytes_of([7u32, 8, 9].as_ptr(), 3)]);
        let s = std::mem::take(&mut f.words);
        assert_eq!((s[0] & 0xffff, s[0] >> 16), (Plain::DRAW_INDEXED as u64, 5));
        assert_eq!(<i32 as Word>::unword(s[4]), -7);
        let w = &s[6..];
        assert_eq!((w[0] & 0xffff, w[0] >> 16, w[1]), (VIEWPORTS, 4, 1));
        // SAFETY: what was written just now.
        assert_eq!(unsafe { *at::<[f32; 6]>(&w[1..], 1, 1) }, viewport);
        let w = &w[5..];
        assert_eq!((w[0] & 0xffff, w[0] >> 16), (COMPUTE_CONSTANTS, 4));
        // SAFETY: as above.
        assert_eq!(unsafe { *at::<[u32; 3]>(&w[1..], 2, 3) }, [7, 8, 9]);
        assert!(at::<u32>(&w[1..], 2, 0).is_null());
    }

    /// A view's record is the one at the call, also if its slot is written
    /// again right after.
    #[test]
    fn a_target_is_the_one_at_the_call() {
        let mut slot = [0x5256_5476u64, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
        let kept = record(slot.as_ptr() as u64);
        slot[1] = 99;
        assert_eq!(slot[1], 99);
        assert_eq!(kept[1], 2);
        assert_eq!(record(0), [0; RECORD]);
    }

    /// A list the title submits is translated before lists not submitted yet,
    /// even those that were waiting longer; among each, first come first.
    #[test]
    fn submitted_lists_go_first() {
        let [a, b, c, d] = [0, 1, 2, 3].map(|_| Arc::new(Recording::new(0)));
        let mut ready = Ready { urgent: VecDeque::new(), other: VecDeque::new() };
        [&a, &b, &c].into_iter().for_each(|r| ready.push(r.clone()));
        b.urgent.store(true, Relaxed);
        ready.hurry(&b);
        d.urgent.store(true, Relaxed);
        ready.push(d.clone());
        let order: Vec<_> = std::iter::from_fn(|| ready.pop()).collect();
        let want = [&b, &d, &a, &c];
        assert_eq!(order.len(), want.len());
        assert!(order.iter().zip(want).all(|(got, want)| Arc::ptr_eq(got, want)), "order {:?}", order.iter().map(|r| [&a, &b, &c, &d].iter().position(|x| Arc::ptr_eq(x, r))).collect::<Vec<_>>());
    }

    /// A call written as [`Front::put_with`] writes it.
    fn call(op: u64, args: &[u64], blob: &[u8]) -> Vec<u64> {
        let mut words = vec![0; 1 + args.len() + blob.len().div_ceil(8)];
        words[1..1 + args.len()].copy_from_slice(args);
        for (k, b) in blob.iter().enumerate() {
            words[1 + args.len() + k / 8] |= u64::from(*b) << (k % 8 * 8);
        }
        words[0] = op | ((words.len() - 1) as u64) << 16;
        words
    }

    /// Every call that sets state is kept by the scan a part of a split list
    /// starts from: one call of each changes what [`crate::draw::State::carry`]
    /// takes. (`HEAPS` looks its heaps up, which needs a device.)
    #[test]
    fn the_scan_keeps_every_state_call() {
        let floats = |v: &[f32]| v.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>();
        let rect = [1i32, 2, 3, 4].iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
        let constants = [5u32, 6].iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
        let view = [0x40u8; 16];
        let calls: Vec<(&str, Vec<u64>)> = vec![
            ("RESET", call(RESET, &[0x50], &[])),
            ("TOPOLOGY", call(Plain::TOPOLOGY as u64, &[5], &[])),
            ("STENCIL_REF", call(Plain::STENCIL_REF as u64, &[3], &[])),
            ("DEPTH_BOUNDS", call(Plain::DEPTH_BOUNDS as u64, &[0.25f32.word(), 0.75f32.word()], &[])),
            ("COMPUTE_TABLE", call(Plain::COMPUTE_TABLE as u64, &[1, 0x10], &[])),
            ("GRAPHICS_TABLE", call(Plain::GRAPHICS_TABLE as u64, &[1, 0x10], &[])),
            ("COMPUTE_CONSTANT", call(Plain::COMPUTE_CONSTANT as u64, &[0, 7, 0], &[])),
            ("GRAPHICS_CONSTANT", call(Plain::GRAPHICS_CONSTANT as u64, &[0, 7, 0], &[])),
            ("COMPUTE_VIEW", call(Plain::COMPUTE_VIEW as u64, &[0, 0x20], &[])),
            ("GRAPHICS_VIEW", call(Plain::GRAPHICS_VIEW as u64, &[0, 0x20], &[])),
            ("SET_PIPELINE", call(Plain::SET_PIPELINE as u64, &[0x30], &[])),
            ("VIEWPORTS", call(VIEWPORTS, &[1], &floats(&[0.0, 0.0, 64.0, 32.0, 0.0, 1.0]))),
            ("SCISSORS", call(SCISSORS, &[1], &rect)),
            ("BLEND_FACTOR", call(BLEND_FACTOR, &[1], &floats(&[0.5; 4]))),
            ("COMPUTE_CONSTANTS", call(COMPUTE_CONSTANTS, &[2, 2], &constants)),
            ("GRAPHICS_CONSTANTS", call(GRAPHICS_CONSTANTS, &[2, 2], &constants)),
            ("INDEX_BUFFER", call(INDEX_BUFFER, &[1], &view[..size_of::<IndexView>()])),
            ("VERTEX_BUFFERS", call(VERTEX_BUFFERS, &[1 << 32, 1], &view[..size_of::<VertexView>()])),
            ("TARGETS", call(TARGETS, &[1, 1, 0], &[0; RECORD * 8])),
        ];
        let missed: Vec<&str> = calls
            .iter()
            .filter(|(_, stream)| {
                let mut state = crate::draw::State::default();
                scan(&mut state, stream);
                crate::draw::State::default().carried_differs(&state.carry()).is_none()
            })
            .map(|(name, _)| *name)
            .collect();
        assert!(missed.is_empty(), "calls the scan does not keep: {missed:?}");
    }

    /// A big closed backlog of draws is split at chunk ends into parts of
    /// about as many calls; one with a copy, a value wait, or too few calls
    /// is not.
    #[test]
    fn backlogs_split_where_they_may() {
        let draws = |n: usize| (0..n).flat_map(|_| call(Plain::DRAW as u64, &[3, 1, 0, 0], &[])).collect::<Vec<u64>>();
        let backlog = |chunks: Vec<Vec<u64>>| chunks.into_iter().collect::<VecDeque<_>>();
        let mut first = call(RESET, &[0], &[]);
        first.extend(draws(199));
        let big = backlog(vec![first, draws(200), draws(200), draws(200)]);
        assert_eq!(split_points(&big, 600, 4), Ok(vec![1, 2, 3]));
        assert_eq!(split_points(&big, 600, 2), Ok(vec![2]));
        let mut copied = big.clone();
        copied[2].extend(call(COPY_TEXTURE, &[0, 0], &[]));
        assert_eq!(split_points(&copied, 600, 4), Err(Refusal::Copies));
        let mut waited = big.clone();
        waited[1].extend(call(Plain::WAIT_VALUE as u64, &[0, 0, 0], &[]));
        assert_eq!(split_points(&waited, 600, 4), Err(Refusal::Values));
        assert_eq!(split_points(&backlog(vec![draws(100), draws(100)]), 600, 4), Err(Refusal::Small));
        // Too small is said first: a short list's wait is no reason it is not split.
        let mut short = backlog(vec![draws(100), draws(100)]);
        short[0].extend(call(Plain::WAIT_VALUE as u64, &[0, 0, 0], &[]));
        assert_eq!(split_points(&short, 600, 4), Err(Refusal::Small));
    }
}
