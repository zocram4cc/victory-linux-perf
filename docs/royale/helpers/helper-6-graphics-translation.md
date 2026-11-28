# Helper 6: translating the 0x1c8 graphics programs' code

Read `common.md` first, then `helper-2-graphics-1c8.md`. Helper 2 works out the 0x1c8 description format and rebuilds the programs into the layer's existing native graphics path. **You make their code translate:** the instructions and patterns of the graphics stages (vertex, pixel, primitive / NGG, mesh) the title's 10,206 graphics programs use and the translator does not handle yet.

You and helper 2 share the 0x1c8 front. Agree through the owner on the format and the harness (`examples/p4_gfx.rs`, helper 2's). Until it exists, work straight from the code in the dump.

**Also not yours: the primitive shader stage (NGG) as a whole** (stage data, mapping to a host mesh shader). Helper 7 owns it (`helper-7-primitive-shaders.md`): 70 % of the 0x1c8 pipelines. You cover the vertex and pixel stages' instructions, and the instructions inside primitive shaders that are not stage-specific (ALU, memory, image), coordinating with helper 7.

**Not yours:**
- the joins proofs (helper 1);
- lane masks, whole-wave sections, waterfall EXEC masks (`structure.rs`, `emit/wave.rs`: the earlier helper's). If a graphics program stops on one of those, count it and hand it on.

## What is known

- **The translator already translates native GFX10 graphics code:** the title's ordinary shaders are native too. Hardware stages: `HwStage` in `crates/victory-shader/src/native.rs`. Exports, interpolation and the rest: `crates/victory-shader/src/emit/`. The question is which **instructions and shapes the 0x1c8 programs use that ordinary pipelines did not**.
- **0x1c8 directories** in the dump (`1c8_<code address>/`) hold eight (address, size) pieces, `w<word>_<size>.bin` (words 1, 3, 5 … 15). The dump's key is `w(5) ^ (w(9) << 1)`, so words 5 and 9 are likely the two code pointers (vertex or primitive stage, pixel stage). Confirm it: a code piece disassembles cleanly with `llvm-mc --disassemble -arch=amdgcn -mcpu=gfx1030` and ends in `s_endpgm`.

## What to do

1. **Census the code.** For every 0x1c8 directory, disassemble the code pieces and count:
   - each opcode, over all programs and per stage;
   - the export targets (`exp pos*`, `exp param*`, `exp mrt*`, primitive exports);
   - interpolation (`v_interp_*`, `lds_param_load` if any), `gs_alloc_req`-style NGG messages (`s_sendmsg`), mesh and amplification shapes.

   Compare the opcodes with what the translator lowers: an opcode the lowering does not name is refused with "… is not supported". The `p4_fspx` harness, on a container you build by hand or with helper 2's code, tells you the real blockers.
2. **Write the census** in `docs/royale/p4-1c8-code.md`:
   - opcodes by count;
   - which are supported, which not;
   - the shapes new to the translator, with two real programs and offsets for each.
3. **Translate them,** largest first, one per commit, each **exact**:
   - **From the ISA's definition and a differential case**, where the console compiler can produce the pattern from HLSL. The owner runs those against the console compiler: write the HLSL case in `crates/victory-shader/src/emit/diff_tests.rs` (graphics cases exist there) even if you cannot run it yourself.
   - **Interpolation and exports:** the exact rounding, the precision (16-bit exports, `compr`), and which lanes and which primitives.
   - **NGG / primitive shaders:** the vertex and primitive counts the program asks for (`s_sendmsg` with the allocation request), and how the layer's existing primitive or mesh path maps them. Find what the ordinary title pipelines already do here before adding anything.
   - **Unit tests** for each accepted shape, and for a near shape that must still be refused.
4. **Never guess.** An opcode whose exact behaviour you cannot establish stays refused, written down with what is missing.

## Done means

- the census;
- the largest graphics-only blockers translated exactly, with tests and differential cases written;
- counts of 0x1c8 programs that translate, before and after each step, once helper 2's harness exists (until then, the opcode coverage);
- no program of the 0x218 harness lost: run it before and after too.
