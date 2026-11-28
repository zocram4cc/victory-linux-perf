# Helper 6, report 1: census of the 0x1c8 code

For the owner, in the form `common.md` asks for. Branch: `help/graphics-translation`. At the time of writing no code is changed; the census document (`docs/royale/p4-1c8-code.md`) and the first lowerings follow on the same branch. GPU and OS: RTX 5080, NVIDIA 620.70, Linux 7.2, GE-Proton11-14 with a view-tree wineserver, Series X profile. Nothing from the dump is in the repository: program names, offsets and counts only.

## Dump and setup

- Own dump: 2,680 `218_` and 10,206 `1c8_` directories, the same as yours. All written in the first 13 s after start.
- `cargo test --release -p victory-shader`: 217 passed.
- `common.md` cites `docs/p4-native-compute.md` and `docs/p4-families.txt`; neither is in the repository (`bench/p4-full-families.txt` is).

## Census (the translator's own decoder, `gfx10::decode`; no program failed to decode)

| stage | distinct programs | pipelines | instructions |
|---|---|---|---|
| pixel (words 5/6) | 9,923 | 10,185 | 17.0 M |
| vertex (words 9/10) | 1,331 | 3,073 | 0.66 M |
| primitive (words 13/14) | 5,327 | 7,133 | 5.6 M |

336 opcode names are in use; the lowering does not name 3 of them. The large blockers are forms the lowering refuses, not opcodes.

## Blocker 1: compressed colour exports. 8,011 of 9,923 pixel programs (80.7 %), 8,131 pipelines

- Examples: `1c8_0000000f05df1a00` at 0x294, `1c8_0000000f0a3dd800` at 0x1130.
- Console code: `exp mrt<n>` with `compr` set, two halves a dword, channel masks 0xf, 0x3 and 0xc. Most common: `mrt0 compr en=0xf` in 5,281 programs.
- What it does: the pipeline's final pixel code exports 16-bit channels for its render-target format. Ordinary shaders never show this because their exports are patched to 32 bits before translation (`patched_code`).
- Translator today: `export` in `emit/lower.rs` returns "a compressed export".
- The halves cannot be typed from the instruction that made them. Dwords sent by compressed exports come from `v_fma_mixhi_f16` (25,724), `v_cvt_pkrtz_f16_f32` (14,134), `v_fma_mixlo_f16` (3,478), `v_mov_b32` (2,194), `v_cndmask_b32` (408) and a few others.
- **Finding for the format map (helper 2):** in vertex-shader pipelines the pipeline header dword at +0x70 holds 4 bits per render target, and it agrees with the code: programs packing with `v_cvt_pkrtz_f16_f32` have 4, `v_cvt_pknorm_u16_f32` 5, `v_cvt_pknorm_i16_f32` 6, `v_cvt_pk_u16_u32` 7. Checked on `1c8_0000001109c21c00` (0x7), `1c8_000000110a155000` (0x5), `1c8_000000110e001b00` (0x54), `1c8_0000001109403100` (0x6). Top values over the 3,073: `0x4` in 1,486, `0x9` in 461, `0x44` in 433. In the 7,133 primitive-shader pipelines that offset holds another field (`0x20040080` in all), so the word sits elsewhere there: not located.
- Status: observed, not proven for every pipeline. Proposed: accept a compressed export only when the stage data gives the target's export format; refuse otherwise.
- **Request:** the format has to reach the translator in the pixel stage data (`native.rs`, helper 2's file). Who adds it? Until then I can only test the lowering against hand-made stage data.
- **Question:** do the stage data patches of ordinary shaders hold the 16-bit export forms? If so, a differential case can cover them.

## Blocker 2: typed loads by vertex index. 297 of 1,331 vertex programs (22.3 %), 504 pipelines

- Examples: `1c8_0000001100644400` at 0x5c, `1c8_00000011006c9700` at 0x5c.
- Console code: `tbuffer_load_format_*` with `idxen` (formats 56, 1, 5, 14, 50, 71 in this form). The offset form (`offen`) is lowered today.
- Translator today: "a typed-format load by index".
- All ten formats used by vertex loads (1, 5, 8, 14, 24, 27, 50, 56, 60, 71) are in `buffer_format`.
- 4,570 primitive programs also use typed loads (they fetch vertices themselves).
- Status: not started. First step is to read how the layer binds vertex buffers for ordinary native vertex shaders and where the stride is.

## Blocker 3: three pack conversions. 18 pixel programs, 25 pipelines

- `v_cvt_pk_u16_u32`: `1c8_0000000f0e285800` at 0x510, `1c8_0000001109c21c00` at 0x228.
- `v_cvt_pknorm_u16_f32`: `1c8_000000110a155000` at 0x318, `1c8_000000110e001b00` at 0x940.
- `v_cvt_pknorm_i16_f32`: `1c8_0000001109403100` at 0x84, `1c8_0000001109406400` at 0xce8.
- They feed compressed exports to integer and normalised 16-bit targets. To be lowered from the ISA's definitions, with differential cases written for you to run.

## Not blockers by opcode; to be confirmed when programs can be rebuilt

- Interpolation: only `v_interp_p1_f32`, `v_interp_p2_f32`, `v_interp_mov_f32`; all lowered today.
- Pixel programs with buffer stores (520; 488 with 16-bit data), image stores (469), image atomics (540). Vertex programs storing three dwords to a buffer: 439 (33 %).
- DPP in 5,798 pixel programs.

## Handed on

- `pos1` exports: 22 vertex programs in 414 pipelines, 1,133 primitive programs. The lowering reads `pos1` as clip distances and refuses the other meanings; which it is needs stage data (helpers 2 and 7).
- Every primitive program: `s_sendmsg` 0x9, `ds_read_b32` / `ds_write_b32`, a `prim` export (helper 7).

## Limit of these numbers

The translator cannot run on a 0x1c8 stage until its stage data can be rebuilt, so these are counts of forms, not of programs that translate.

## What I do next, unless you say otherwise

1. `docs/royale/p4-1c8-code.md` with the census (counts and addresses, no disassembly), and the census tool as `crates/victory-shader/examples/p4_1c8_census.rs` (beside helper 2's planned harness; drop it if unwanted).
2. The three pack conversions, then compressed exports, then typed loads by index: one per commit, unit tests for the accepted shape and a near shape that stays refused, differential cases written, the 0x218 harness before and after with none lost.
