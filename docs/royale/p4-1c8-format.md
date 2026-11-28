# P.4: the 0x1c8 descriptions (graphics programs)

Device method 0x1c8 takes a description of a graphics pipeline, and the title goes without the
pipeline when the call fails, as it always does today. This is the layout of those descriptions as
observed in a dump (`VICTORY_NATIVE_PSO_DUMP`), in the style of the 0x218 table in the README
(section 3). Every word below is explained from data, or marked unknown.

**The dump it was read from:** 10,204 `1c8_` directories (the owner's: 10,206) and 2,680 `218_`
(the same as the owner's). RTX 4080 SUPER, Linux 7.3, Proton Experimental 11 with vkd3d-proton
71cae09, branch `help/graphics-1c8` on `k7900` at `2629f341`. The analysis read every directory;
no part of the dump is in the repository.

## The description

16 words of 8 bytes (0x80). Words 17 to 31 of the 0x100 bytes the dump saves are zero in all
10,204, so the description ends at word 16.

| words | what | how it is known |
|---|---|---|
| 0 | the root signature (as 0x218's word 0) | `root.bin` is a root signature in all 10,204 |
| (1, 2) | the **pipeline header**: 0x17c to 0x1f0 bytes, 14 sizes | present in all; see below |
| (3, 4) | unknown, 0x50 bytes in 9,417, 0x78 to 0x154 in the other 787 | present in all; see below |
| (5, 6) | **pixel shader** code (GFX10) | it exports to render targets (`exp mrt<n>`) and ends with `s_endpgm` |
| (7, 8) | the pixel shader's **stage metadata** | layout below; present exactly when (5, 6) is |
| (9, 10) | **vertex shader** code (hardware VS stage) | it exports `pos` and `param`, no `prim`, no `s_sendmsg` |
| (11, 12) | the vertex shader's stage metadata | present exactly when (9, 10) is |
| (13, 14) | **primitive shader** code (NGG: the merged ES/GS stage) | it exports `pos`, `param` and `prim`, and sends `MSG_GS_ALLOC_REQ` |
| (15, 16) | the primitive shader's stage metadata | present exactly when (13, 14) is |

A description uses either the vertex shader or the primitive shader, never both:

| pieces present | descriptions | the pipeline |
|---|---|---|
| 1, 3, 5/7, 13/15 | 7,132 | primitive shader + pixel shader |
| 1, 3, 5/7, 9/11 | 3,051 | vertex shader + pixel shader |
| 1, 3, 9/11 | 20 | vertex shader alone (no pixel shader: depth only) |
| 1, 3, 13/15 | 1 | primitive shader alone (see "The dump's key") |

The stages were told apart by disassembling one description of each shape with
`llvm-mc --disassemble -arch=amdgcn -mcpu=gfx1030`, then checked over all of them by their
metadata (below), which every stage piece of all 10,204 has in the same layout.

## The stage metadata (words 7, 11, 15)

The same records as 0x218's program metadata (FSPX kind 7, `native::fspx_program`), behind a shorter
header:

```text
+0x00 u32 2                 (0x218: 0x403)
+0x04 u32 size - 0xc         (0x218: size - 0x14)
+0x08 u32 code dwords        the program's length; the code piece is up to 0x100 bytes longer
+0x0c u8 0x40, u8 first user-data dword (4, or 0x84: bit 7 unknown), u8 count of 0x41 records, u8 ?
                             (0x218 has the same three u8 at +0x14, after a u64 0)
+0x10 32-byte records, each a u32 tag: 0x41 a resource, 0x42 a view, 0x43 the shader hash (last)
```

Checked over all 20,387 stage pieces of the dump (10,183 pixel, 3,071 vertex, 7,133 primitive):
the header holds in every one, the code length fits its code piece in every one, the tags are 0x41
(333,133 records), 0x42 (301,789) and 0x43 (20,387, one per piece), and nothing else.

## The pipeline header (words 1, 2)

A fixed-layout block of register values, not (register, value) pairs. Its first dword is
`0x0540d800` in 9,417 descriptions, `0x0540d808` in 781 and `0x0540d810` in 6.

What is known of it so far, and what is not:
- Two runs of eight dwords (+0x124 to +0x140 and +0x154 to +0x170 in the example read) look like
  state for each of eight render targets: in each run seven are equal and the second differs, and
  that example's pixel shader exports to two (`mrt0`, `mrt1`). Not checked further: **unknown**
  until matched with data over many descriptions.
- The first dword's bits 3 and 4 go with the size of words (3, 4): the 9,417 with `0x0540d800` are
  exactly the 9,417 whose (3, 4) is 0x50 bytes. **What they mean is unknown.**
- The pixel shader's input interpolation, export formats and the vertex or primitive shader's
  output layout (what the translator takes from FSSM stage data for ordinary shaders, see below) are
  expected here or in (3, 4). **Not located yet**: to be found field by field, by data, for step 3.

## Words (3, 4)

Unknown. 0x50 bytes in 9,417 descriptions, larger (0x78, 0x98, 0x9c, 0xbc, ... 0x154) in the 787
whose header's first dword has bit 3 or 4 set. Its first dword differs in nearly every description.

## What the translator takes today, and what follows for 0x1c8

The title's ordinary shaders reach the translator as FSSM records in a `DXIL` part's `XDAT` table
(`native::native_programs`): each stage record carries the code, the root layout and used
resources, and stage data. `native.rs` reads stage data for the VS, PS, mesh and compute stages;
"merged stages keep their stage data in another layout (not read)", and `emit::translate` takes
only `Vs`, `Ps`, `Cs` and `Ms` programs.

So, for rebuilding 0x1c8 (step 3 of the brief):
- the **vertex shader + pixel shader** pipelines (3,071 with a vertex shader) are the first target;
- the **primitive shader** pipelines (7,133, 70 %) need the translator to take the merged GS stage
  first. That is helper 6's area (`docs/royale/helpers/helper-6-graphics-translation.md`).

## The dump's key

`dump_native` names a 0x1c8 description by `w(5) ^ (w(9) << 1)`, its pixel and vertex shaders'
code. A primitive-shader pipeline without a pixel shader has neither, so all of them share the key
0: the dump keeps the first, `1c8_0000000000000000`, and drops the others. How many there are is not
known from the dump. Taking word 13 into the key only where words 5 and 9 are both 0 would keep
every directory name of today and save the rest.

## Still to find

- the header's fields, one by one, against the stage data the translator needs;
- words (3, 4);
- bit 7 of the metadata's user-data byte (4 or 0x84) and its fourth byte;
- whether the 0x218 heap placement rule (heaps in the last user SGPRs, from the root signature's
  flags) holds for these stages: a census of the code's heap loads, before it is used.
