# Helper 2: 0x1c8, the title's graphics programs (10,206 descriptions)

Read `common.md` first. Your area: device method 0x1c8, end to end up to the translator's input:
- `crates/victory-gpu/src/device.rs` (the 0x1c8 path);
- `crates/victory-shader/src/native.rs` (graphics programs);
- a new example harness.

## What is known

- **The 0x218 descriptions** (compute) are FSPX programs taken apart; `device::native_compute` puts them together again. Read it with `native::fspx_program`: it is the model to follow.
- **0x1c8 descriptions:** `dump_native` in `device.rs` saves the description, the root signature and **eight (address, size) pairs** (words 1/2, 3/4 … 15/16) as `w<word>_<size>.bin`. A typical directory: `desc.bin`, `root.bin`, `w1_1e0.bin`, `w3_50.bin`, `w5_380.bin`, `w7_70.bin`, `w13_740.bin`, `w15_110.bin`.
- **The key** for 0x1c8 in the dump is `w(5) ^ (w(9) << 1)`, likely two code pointers (vertex or primitive stage, and pixel stage).
- **The translator already translates native GFX10 graphics code:** the title's ordinary shaders are native code too. See the hardware stages in `native.rs` (`HwStage`) and the exports and interpolation in `emit/lower.rs`. You should not need new instruction support to start; you need the **container** the existing path takes.
- **The game today goes without every 0x1c8 pipeline:** the log says "a pipeline creation method that is not implemented: the title goes without this pipeline slot=0x1c8".

## What to do

1. **Make your own dump** (see `common.md`) and compare its 0x1c8 count with 10,206.
2. **Map the pieces.** For a few dozen descriptions, identify each pair:
   - **code** (disassembles cleanly as GFX10 with `llvm-mc`);
   - **pipeline registers** (as in kind 0 of FSPX: RSRC1/RSRC2, the stage's user SGPRs; for graphics also vertex inputs, interpolation and export formats);
   - **metadata** (resource and view records, as kind 7 for compute);
   - **hashes.**

   Census across all 10,206 how many pairs each description has and which sizes. Write the table in `docs/royale/p4-1c8-format.md` in the style of the 0x218 table in `docs/p4-native-compute.md`.
3. **Find the format the existing native graphics path takes** (how the layer feeds the title's ordinary native vertex, pixel, primitive and mesh shaders to the translator). Write `native::graphics_program` (or similar) that rebuilds a 0x1c8 description into it.
4. **Write an offline harness**, `examples/p4_gfx.rs`, like `examples/p4_fspx.rs`:
   - over the dump: how many rebuild, how many translate, the blockers by reason;
   - `--ok <file>` for the list.
5. **Only then the layer side:**
   - `device.rs`: 0x1c8 rebuilt and created as a graphics pipeline, behind `VICTORY_NATIVE_GRAPHICS=1`, off by default, with `VICTORY_NATIVE_GRAPHICS_ONLY=<list>` as for compute;
   - a pipeline only for programs that translate (as `native_compute` does).

## Rules for this area

- **Description words you cannot explain** with data: write them down as unknown, do not guess.
- **The heap placement rule** for compute (heaps in the last user SGPRs, from the root signature flags) may or may not hold for graphics. **Check it with data** (a census of the code's heap loads) before using it.
- **Turning it on in game:** whole families only, judged by screenshots against plain runs.

## Done means

- the format table, with every word explained or marked unknown;
- the harness, with a count of rebuilt and translating programs and their blockers;
- the layer path behind its switch.
