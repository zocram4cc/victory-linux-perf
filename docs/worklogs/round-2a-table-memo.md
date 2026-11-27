# Worklog: port VICTORY_TABLE_MEMO (round 2a)

## Task
Port the `VICTORY_TABLE_MEMO` machinery (foxvic merge-status row 1) out of
scarlett squash commits `c45b43e` (table memo core) and `50bd954`
(`VICTORY_TABLE_MEMO_SLOTS` extension) into our `draw.rs` bind path
(`memory_ready`/`early_textures` lineage). Per-frame memo so repeated table
entries (81% of ~54k entries/frame in the mined profile) skip re-resolution.

Source: `git -C ~/Downloads/klbf-lab show c45b43e -- crates/victory-gpu/src/draw.rs`
(saved `scratch-r2a/c45b43e-draw.diff`) and the 50bd954 counterpart.

## Plan
1. Red baseline: `cargo test -p victory-shader` (native) and
   `cargo xwin check -p victory-gpu -p victory-shader --all-targets` before.
2. draw.rs: EntryKey/EntryMemo/Seen + copy_of/memo_copy/copy_stands,
   table_memo()/table_memo_slots(), MEMO counters + table_memo_line.
3. draw.rs State: entry_memo/view_memo fields, entry_begin/entry_end,
   root_view_memo/root_ready_memo; wire table_entry, tables (known-fresh +
   the two listed-view slots of 50bd954), bind root views, root_uav,
   root_srv_table.
4. host.rs: HostList::deferred_steps (scarlett's HostList has it, ours does
   not); table_memo_line in the per-second meter line.
5. Green: xwin check gate; victory-shader native 213/0 again.
6. Second commit for VICTORY_LIST_HOLD only if it extracts cleanly — it
   does not: it is the `now` half of CopyBatch/list_batch (row 2), which
   does not exist in our tree. See below.

## Step 0 — Red baseline
Done: nothing changed yet.
Test: `cargo test -p victory-shader` → 213 passed; 0 failed; 2 ignored (RC=0).
Test: `cargo xwin check --target x86_64-pc-windows-msvc -p victory-gpu -p victory-shader --all-targets` → RC=0, 21 pre-existing warnings.

## Step 1 — Port the memo (commit 1, scarlett authorship)
Done:
- `draw.rs` +376: State fields `entry_memo`/`view_memo`; `EntryKey`/
  `EntryMemo`/`Seen` + `copy_of`/`memo_copy`/`copy_stands`; `table_memo()`/
  `table_memo_slots()`; `MEMO` counters + `memo_count` + `table_memo_line`;
  `State::entry_begin`/`entry_end`/`root_view_memo`/`root_ready_memo`;
  `table_entry` split into memo wrapper + `table_entry_whole`; `tables()`
  known-fresh loop memoized; the two 50bd954 `table_memo_slots` sites in
  `tables()` (listed-view not known ready; made from the title's); `bind`
  root views through `root_view_memo`; `root_uav`/`root_srv_table` refreshes
  through `root_ready_memo`; `tables_done` clears both memos.
- `host.rs` +8: `HostList::deferred_steps` (scarlett's HostList already had
  it; ours did not); `crate::draw::table_memo_line(frames)` in the meter's
  per-second line (scarlett calls it at the same place, host.rs:9319).
Adaptations (all deliberate, none change memo semantics):
1. Our `readable` has no `record` parameter (scarlett's gained one in the
   same squash, for other switches); the memo never uses `record`.
2. `deferred_steps` added to our HostList — same definition
   (`self.deferred().copies.len()`); our `defer_refresh` dedups per
   (copy, range) and pushes one step, same as scarlett's.
3. The two `root_ready_memo` closures use `|_|`/`|list|` matching our
   `ready`/`refresh` shapes; scarlett's `ready` closure captured `list`
   itself, ours does too (so `|_|` there).
4. `root_uav`: `#[cfg(feature = "diagnostics")] let pipeline = self.pipeline;`
   + `wide_write(a, len, pipeline)` — scarlett's exact fix so the closure
   stops capturing `self` (a `&mut self` method call and the closure would
   otherwise conflict in diag builds).
5. 50bd954's listed-view site also calls
   `crate::residency::take_staging_deferred()` twice — that API is scarlett's
   staging-deferred residency work, not in our tree; ported without it,
   matching our surrounding code (which sets `listed.ready` unconditionally
   for Srv, as before).
6. No `LIST_HOLD`: its `batch.now` lives in `make_listed_batched`/`CopyBatch`
   (row 2, `list_batch`), absent from our tree — second commit dropped.
7. `entry_begin` reads the 32 descriptor bytes at `handle` before
   `table_entry_whole` runs `heap_of` — scarlett's order, kept verbatim.
   Safe for the same reason her tree's is: `handle` lies in the title's
   own table memory, which the title itself reads (it authored the table),
   so a table root the title set names mapped title memory. This tree
   already reads the same handle space unchecked before any heap check —
   the `RecordHash` loop, `record_at` and `crate::descriptor::view(handle)`
   in `tables` all read raw slots at `table + k*32` under only the
   group-level span check. Not reordered behind `heap_of` because: (a)
   port fidelity — the memo's observable order of reads (verify mode
   counts against it) then diverges from scarlett's, and (b) the address
   is title table memory, so the read is within mapped title memory
   either way. The residual difference from our pre-port code: with the
   switch on, a direct entry whose handle falls outside the bound heaps
   now reads 32 title bytes before `heap_of` says no. Not verified: no
   capture run has exercised a direct entry outside the bound heaps with
   `VICTORY_TABLE_MEMO=1`; if such an entry exists, the read is into
   whatever title memory the address names.
Test: `cargo xwin check --target x86_64-pc-windows-msvc -p victory-gpu -p victory-shader --all-targets` → RC=0, 21 warnings (baseline unchanged).
Test: `cargo xwin check --target x86_64-pc-windows-msvc -p victory-gpu --all-targets --features diagnostics` → RC=0 (the +1 warning vs default is pre-existing, `replay/play/look.rs:466`).
Test: `cargo test -p victory-shader` → 213 passed; 0 failed; 2 ignored (RC=0).
Not done: memo unit tests — none exist in either diff. No game run possible
(this round): the switch's own per-frame meter line and the verify mode are
unverified against a capture run.

## Decisions taken
- Default OFF, kept (scarlett's default is off: `0 off (default), 1 on,
  2 verify`); ours stays off behind `VICTORY_TABLE_MEMO=1`/`verify`.
- Adaptation: our `readable` is `fn readable(list, kind, view)` with no
  `record` parameter (scarlett's gained one in the same squash); the memo
  does not use `record`, so no signature change.
- Adaption: `deferred_steps()` added to our HostList (scarlett's
  `self.deferred().copies.len()`); our Deferred has the same `copies`
  vector, `defer_refresh` pushes one step per new range — same meaning.
- Our root_view has no `crate::host::refresh_kind` diagnostics call
  (that is 50bd954's refresh meter, not ported); the memo wrapper only
  wraps the `root_view` call.
- 50bd954's `table_memo_slots` sites use `crate::residency::
  take_staging_deferred()` — not in our tree (their staging-deferred
  residency work); the listed-view site is ported without it, matching
  our current code around it.
- LIST_HOLD: skipped (see below), no second commit.
