# Helper 4: verification, soundness, small blockers

Read `common.md` first. Your area:
- tests in `crates/victory-shader` (unit tests, differential cases if you have your own access to the console compiler);
- small, self-contained fixes in `emit/lower.rs`.

**Not yours:** the proofs about joins (helper 1), `structure.rs` and `emit/wave.rs` (the earlier helper).

## 1. Review the most recent steps for soundness

They were each checked by one differential case or by the ISA's definition. Look for any input where they would produce something the console would not. For each, write a unit test of the accepted shape and of a near shape that must be refused, or a fix if you find a hole.

- **Code-table buffer loads** (`code_dword` and the "built around a table in the program's code" branch of the buffer loads in `emit/lower.rs`). The console reads 0 past the descriptor's record count. Check:
  - the bound;
  - the offset relative to the table's start;
  - loads of several dwords crossing the end;
  - a negative or huge per-lane index.
- **Global accesses with a scalar base** (`memory_flat`, `saddr`): the address is SGPR pair + zero-extended VGPR + offset. Check the carry into the high word, and the `off` sign. No differential case exists (the harness has no title memory by address): say how it could be tested.
- **Integer `clamp`** on `v_add_nc_u32` / `v_sub_nc_u32` / `v_subrev_nc_u32`: saturation. `v_subrev` swaps the operands: is the comparison swapped too?
- **`buffer_atomic_sub`**: an add of the negation, with and without the returned old value.
- **Ray tests whose descriptor words come through joins or `s_bfm` constants** (`resource.rs`, the `image_bvh` branch): `one_leaf` and `bfm_folded`. Could a join of two *different* constants be taken as one?
- **DPP compares** and **`ds_append` / `ds_consume`**: the lanes that write, and the case of a console wave run as two host halves (refused today: is that refusal complete?).
- **Heap placement from the root signature flags** (`native::fspx_program`, `FSPX_ROOT_FLAGS`): flags `0x0`, `0x400`, `0x800`, `0xc00`; a table where the flags put a heap must be refused. Unit tests for each.

## 2. The small blockers (each its own commit)

| blocker | programs | example |
|---|---|---|
| a typed root view | 4 | `218_0000000f00321000` |
| a constant operand of `v_pk_fmac_f16` | 2 | `218_0000000f002b5e00` |
| a descriptor read only as data | 1 | `218_0000000f02331f00` |
| copies that do not settle | 1 | `218_0000000f03807e00` |

For each:
1. Read the console code at the failing offset.
2. Find out exactly what the hardware does: the ISA, and a differential case if the console compiler can produce it.
3. Translate it exactly, or document why it stays refused.

## 3. Shortcut 3, buffer dword 1 = stride << 16

`docs/royale/p4-shortcuts.md`: the stride taken from the program's metadata record is assumed to be the descriptor's. Find real evidence either way:
- programs that also build or load the descriptor, where the stride is visible in the code;
- or a differential case with a structured buffer.

Then turn it into a proof, or put it behind a switch.

## 4. Keep the test suite honest

- Every new lowering added since step 45 should have at least one unit test. List the ones that do not, and add them.
- Running the whole harness should stay under the memory bound. Time it before and after your changes.

## Done means

- a short soundness report: each item proven, fixed, or with a test that pins it;
- the small blockers translated or explained;
- shortcut 3 resolved;
- new tests, all passing.
