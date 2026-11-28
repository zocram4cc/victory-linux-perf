# Helper 7: primitive shaders (NGG), 70 % of the 0x1c8 graphics programs

Read `common.md` first, then **`docs/royale/p4-1c8-format.md`** (helper 2's map of the 0x1c8 descriptions, checked against the owner's dump), then `helper-2-graphics-1c8.md` and `helper-6-graphics-translation.md`.

**Your area:** making the translator take the **primitive shader** stage (NGG, the merged ES/GS hardware stage) and run it on the host.
- Helper 2 rebuilds the descriptions.
- Helper 6 covers the instructions of the vertex and pixel stages.
- **You own the primitive stage as a whole:** its stage data, its inputs, its outputs and how it maps to a host stage.

## Why it matters

From the format map:

| pipeline | descriptions | share |
|---|---|---|
| primitive shader + pixel shader | 7,132 | **70 %** |
| vertex shader + pixel shader | 3,051 | |
| one stage, no pixel shader | 21 | |

The translator takes only `Vs`, `Ps`, `Cs` and `Ms` programs today (`emit::translate`). `native.rs` reads stage data for VS, PS, mesh and compute: "merged stages keep their stage data in another layout (not read)". **No primitive-shader pipeline can be translated until that changes.**

## What a primitive shader does (from the code; confirm it with data)

A primitive shader runs per group of vertices and primitives:
- it asks for room with `s_sendmsg` (`MSG_GS_ALLOC_REQ`, the counts in M0);
- it may cull primitives itself;
- it exports positions (`exp pos*`), attributes (`exp param*`) and primitives (`exp prim`: the connectivity of each primitive, plus a null bit for culled ones).

That is close to what a **mesh shader** does on the PC: `SetMeshOutputCounts`, write vertices, write primitive indices. The layer already runs the title's ordinary mesh shaders on host mesh shaders ("host mesh pipeline shaders=[mesh …, pixel …]" in the log). So the natural target is **translating a primitive shader to a host mesh shader**.

Whether that is right is for you to establish with data. It depends on:
- how the program gets its input vertices (from an index buffer the hardware fetched, through the vertex and primitive ids in its VGPRs: `v0`-`v4` in the NGG layout);
- whether it reads vertex buffers itself (it usually does: the console compiler merges the vertex fetch into it);
- how its thread layout maps to a mesh shader's groups.

## What to do

1. **Census** the 7,133 primitive-shader code pieces (word 13 of each 0x1c8 description, see the format map). For each program:
   - the `s_sendmsg` messages and the M0 values before them;
   - the export targets (`pos`, `param`, `prim`) and how many;
   - the input VGPRs it reads before writing them (which system values it uses);
   - LDS use;
   - the user SGPRs;
   - the RSRC registers' relevant fields, from the pipeline header in words (1, 2): find them there with helper 2.

   Group the programs by shape, and write the census in `docs/royale/p4-1c8-primitive.md`.
2. **Find the stage data:**
   - its layout in the stage metadata (word 15) and the pipeline header;
   - what the translator needs that is not in the code: the input and output layout, the primitive type, the vertex count per group, the interpolation the pixel shader expects from each `param`.

   Every field from data, the rest marked unknown.
3. **Design the mapping to a host mesh shader** and write it down before coding:
   - group size;
   - how input vertices and indices reach it (who reads the index buffer);
   - how `MSG_GS_ALLOC_REQ` becomes `SetMeshOutputCounts`;
   - how `exp prim` becomes primitive indices, including culled primitives;
   - how `exp param` lines up with the pixel shader's inputs.

   **Check it against the title's ordinary mesh shaders**: the layer runs them already; see what they look like in native code and how `emit` lowers them.
4. **Implement:**
   - in `native.rs` (stage data) and `emit` (a primitive stage lowered as a mesh shader), behind `VICTORY_NATIVE_PRIMITIVE=1` (off by default) until checked;
   - unit tests;
   - differential cases (HLSL vertex + pixel shaders, which the console compiler turns into primitive shaders) written in `diff_tests.rs` for the owner to run with the console compiler.
5. **Measure** with helper 2's harness (`examples/p4_gfx.rs`) when it exists: how many primitive-shader pipelines translate, and their blockers.

## Rules for this area

- **The hardware behaviour of NGG** (the ISA, the message encodings): from the ISA documentation and the code; anything not established stays refused.
- **Never copy SDK material** (headers, documentation, internal names) into the repo. Describe what the code does.
- **Lane masks, whole-wave sections, waterfall EXEC masks** found inside primitive shaders: count them, and hand them to the earlier helper (`structure.rs`, `emit/wave.rs`).

## Done means

- the census and the stage data written down;
- the mapping designed and documented;
- the primitive stage translating for the largest group of programs, behind its switch, with tests;
- counts with helper 2's harness.
