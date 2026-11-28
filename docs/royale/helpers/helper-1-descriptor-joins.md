# Helper 1: descriptor dwords that reach joins, EXEC restores and stores

Read `common.md` first. Your area: the proofs in `crates/victory-shader/src/emit/lower.rs` and `crates/victory-shader/src/resource.rs`.

**Not yours:**
- lane masks, whole-wave sections and the waterfall loops' EXEC masks (`structure.rs`, `emit/wave.rs`): the earlier helper's;
- the culling chain: helper 3's.

## The blockers

With the root flags and host settings, as the harness runs by default:

| blocker | programs | example |
|---|---|---|
| a descriptor's address or format read as data | 765 | `218_0000000f002d6300` |
| a sampler's descriptor read as data | 90 | `218_0000000f00401700` |
| a constant buffer's descriptor read as data | 34 | `218_0000000f006ad900` |

Part of the 765 are waterfall loops over a per-lane heap index (`v_readfirstlane`, `v_cmpx_eq`, a descriptor load at index × 32, `s_andn2_wrexec` + `s_cbranch_scc1`). Those wait for the EXEC masks in `structure.rs`: leave them. **The rest is yours.**

A first census of the instruction at the failing offset (`K_FULL_ERRORS=1`, then disassemble at the offset) found these shapes, among others:
- **Descriptor dwords stored to memory:** `buffer_store_dwordx3` / `x4` of values built from descriptor words (93 programs then). Is the program copying descriptors into a table of its own? If so, what reads that table later?
- **A sampler or CBV dword reaching an EXEC restore through a reused register:** `s_andn2_b32 exec_lo, R, exec_lo`, `s_orn2_b32 R, R, exec_lo`, `s_xor_b32` (about 80). The same SGPR holds a descriptor dword on one path and a lane mask on another, joined. The existing proofs (`edge_unread`, `descriptor_only`, `compare_only`, atoms proven stale) cover some of these joins, not these.
- **`s_cbranch_scc0` / `s_cbranch_execz` right after such a join.**

## What to do

1. **Census again** on today's code: for each of the three blockers, group the programs by the instruction shape at the failing offset. Separate the waterfall ones; `VICTORY_WHY_WATERFALL=1` tells. The diagnostics:
   - `VICTORY_WHY_DEAD=1` prints `WHY-DEAD` lines;
   - `VICTORY_WHY_IDENTITY=1`;
   - `VICTORY_WHY_STALE=1` (`WHY-STALE`).
2. **For the biggest shape**, read two or three real programs around the offset. Then decide:
   - **Can it be proven** that the descriptor value is never read as data on the paths that use it? Extend the proof (`edge_unread`, `descriptor_only` …) so it accepts exactly that shape and nothing wider.
   - **Is it really read as data** (a descriptor copied into a table)? Then the translator must produce the descriptor's real bytes, as the console would. Work out what the host can give: the layer knows each heap's console start (host words) and the descriptor formats. Write down what is missing.
3. **One shape at a time**, each in its own commit, with:
   - a unit test of the accepted shape, and a test of a near shape that must still be refused;
   - the harness before and after (`--ok` lists compared: lost 0);
   - all 217+ tests passing.
4. **Check soundness against `VICTORY_DEAD_MARKERS`.** With `VICTORY_DEAD_DESCRIPTOR_JOINS=assume`, the layer writes a marker value where a dead dword was assumed and logs if the title reads it. Use it in game on a family your change makes whole: a marker hit means your proof is wrong.

## Done means

- programs that translate where they did not, with proofs and tests;
- in-game screenshots of any family that becomes whole: picture equal to plain runs, several runs.
