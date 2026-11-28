# P.4: the title's own compute programs (device method 0x218), translated

Grand Theft Auto VI asks for about 12,900 pipelines through two console device
methods the layer did not implement (0x1c8 and 0x218); it then goes without
them. This change implements **0x218** (compute) for the programs that can be
translated and proven, behind a switch, **off by default**.

## How to use it

```sh
VICTORY_NATIVE_COMPUTE=1 \
VICTORY_NATIVE_COMPUTE_ONLY='Z:\path\to\docs\p4-families.txt' \
linux/victory-proton.sh
```

- `VICTORY_NATIVE_COMPUTE=1`: 0x218 descriptions are rebuilt into programs and
  translated. Without `_ONLY`, every program that translates is used. That is not
  recommended: a partial set of one family can break the picture (below).
- `VICTORY_NATIVE_COMPUTE_ONLY=<file>`: only the programs listed, one code address
  per line. `docs/p4-families.txt` lists the **13 families (228 programs)**
  checked in game: whole families only, each tried alone and together, picture
  compared with plain runs.
- The first launch after turning it on compiles the new pipelines. The loading bar
  (below) shows it.

## What a 0x218 description is

It is an **FSPX program taken apart**, the format the layer already reads inside
`ACCC` parts (`victory_shader::native::fspx_program`):

| description words | FSPX piece |
|---|---|
| (1, 2), 0x1c bytes | kind 0, pipeline registers: thread-group size, RSRC1 / RSRC2, wave32 flag |
| (3, 4), 0x14 bytes | kind 1, pipeline metadata (a hash) |
| (5, 6), in title GPU memory | kind 6, the GFX10 code |
| (7, 8) | kind 7, program metadata: resource and view records |
| word 0 | the title's root signature (its serialized `RTS0` part) |

`device::native_compute` puts the pieces back together as an FSPX blob inside a
one-part container. It adds a piece of ours with the root signature flags
(`native::FSPX_ROOT_FLAGS`), and the result goes through the normal compute path.

## Heaps from the title's root signature flags

The translator used to deduce from the code where the descriptor heaps sit. It
now reads it from the title's own root signature. The two flag bits are the
standard ones for directly indexed view and sampler heaps.

Collected in game (`VICTORY_NATIVE_ROOT_LOG=1`) for all 2,680 programs:

| flags | programs | heaps indexed directly |
|---|---|---|
| `0xc00` | 1,164 | views and samplers |
| `0x0` | 1,026 | none |
| `0x400` | 483 | views |
| `0x800` | 7 | samplers |

**The rule:** the heaps take the last user SGPRs.
- Both indexed: views in s[n-2], samplers in s[n-1].
- One alone: it in s[n-1].

It was checked both ways, against the old code scan and against a census of the
code's heap loads (index × 32 for views, × 16 for samplers), with no exception.

A listed table where the flags put a heap is refused, not guessed. The code scan
remains only as the fallback when no flags come.

## How translation is checked

**Differential tests** (`crates/victory-shader/src/emit/diff_tests.rs`, with
`VICTORY_CONSOLE_DXC` and `VICTORY_PC_DXC` as before):
1. HLSL is compiled by the console's compiler.
2. The native code that compiler produces is translated by this layer.
3. The result runs on the real GPU and is compared word for word with the same
   HLSL compiled for the PC.

New cases cover what the title's programs needed:
- per-lane constant tables in the code;
- `ds_append`;
- DPP compares;
- `buffer_atomic_sub`;
- saturating unsigned add and subtract;
- partial image stores;
- lane masks.

All compute cases are equal. Each new instruction or pattern was added only after
the console's compiler was seen to emit it for a case, and the case matched.

**The offline harness**, `cargo run --release -p victory-shader --example p4_fspx
-- <dump dir>`, takes a dump of 0x218 descriptions (`VICTORY_NATIVE_PSO_DUMP`) and:
- reports how many translate and why the others do not;
- `--ok <file>` writes the list of those that translate;
- `K_ROOT_FLAGS=<file>` takes the root flags collected in game.

`translate_file` prints a container's parts and user data and can dump the native
code (`--code`).

**State:** 1,552 of 2,680 programs translate.

| what stops the rest | programs |
|---|---|
| a descriptor's address or format read as data (mostly waterfall loops over a per-lane heap index) | 765 |
| samplers read as data | 90 |
| whole-wave section steps | 63 |
| lane masks | 162 |
| others | small |

## Proofs instead of assumptions

Where the console code reads a value the translator cannot follow, it refuses.
It does not guess.

- **Dead descriptor dwords in joins:** taken only where a proof shows they are
  never read on a path that uses them:
  - `edge_unread`;
  - `descriptor_only`;
  - `compare_only`;
  - atoms proven stale.

  `VICTORY_DEAD_DESCRIPTOR_JOINS=assume` is the old assumption, kept for A/B only.
  `=0` turns the proof off.
- **Waterfall loops** (`resource::Tracer::waterfall`): RDNA2's
  `s_andn2_wrexec` + `s_cbranch_scc1` retry is recognized; the current EXEC is
  used for scalar accesses.
- **High halves of table addresses:** proven zero over the paths that reach them
  (`is_zero`, XOR multisets, add with carry), with a work bound of 3,000 steps and
  a refusal past it.
- **Lane-mask handling** (exact `(lo, hi)` pairs in opaque mask atoms,
  `s_ff0`/`s_bcnt0`, and more). This part came from an outside contributor and was
  reviewed, with four lane-mask differential cases.

## Shortcuts (each with a switch, to check by A/B)

1. **Partial image stores merged:** read the texel, replace the masked channels,
   write all four. It assumes one writing thread per texel per dispatch.
   `VICTORY_PARTIAL_IMAGE_STORES=0` turns it off.
2. **Dead descriptor dwords:** see above. `VICTORY_DEAD_MARKERS=1` writes a marker
   value in place of each dead dword at run time and logs it if the title ever
   reads one (`memory.rs`), to catch a wrong proof in game.
3. **Buffer dword 1 = stride << 16:** from the program's metadata record.

Diagnostics (all `VICTORY_WHY_*`, printed by the harness) say why a program does
not translate, instruction by instruction.

## The culling family (`0x33cb3490`): why families are whole or off

Turning on one family alone made half of Jason's house invisible: walls and floor
gone, windows still there. The family is the title's GPU occlusion culling: it
tests bounding boxes against a depth pyramid that **other passes**, not yet
translated, build.

- An early translator step had taken the pyramid's heap address from a misplaced
  heap (the root-flag rule above fixed that).
- Even right, the culling reads a pyramid nobody builds while its builders are
  missing.

It stays **out** of `p4-families.txt` until the families that build the pyramid
translate. `VICTORY_WATCH_RESOURCE=PYRAMID` and `VICTORY_NATIVE_DESC_TRACE` help to
follow it.

**Lesson:** a family whose producers or consumers are still dropped can break the
picture even when each of its programs is right. Turn on whole families only, and
check each one in game.

## Also in this change

- **Renderer port 1: the black picture fixed.** See `docs/port1-black-picture.md`.
  In about 7 runs of 10 the 185 MB heap stayed two Linux mappings and the card read
  zeros from all of it. The fix makes the heap one private mapping on its first
  fresh run, checks at open that the card reads marks the PC wrote, and compares
  card against PC periodically.
  - `VICTORY_PORT_WHOLE=0`: piece by piece, as before.
  - `VICTORY_PORT_CHECK=0`: no checks.
- **Pipeline loading bar:** a box at the bottom centre while 24 or more pipelines
  wait (the start, entering the world): made / all and a percent bar.
  `VICTORY_LOAD_BAR=0` hides it.
- **Integer `clamp`** on unsigned add and subtract, `buffer_atomic_sub`, and
  global accesses with a scalar base. These apply to every translated shader, not
  only 0x218.

## What is next

1. **Lane masks for the EXEC that waterfall loops write** (`structure.rs`): the
   largest single gain.
2. **The whole-wave section steps** (`emit/wave.rs`).
3. **0x1c8:** the graphics pipelines, 10,206 descriptions. Many of the remaining
   artefacts away from the house (objects appearing and vanishing, black surfaces)
   are likely passes still dropped there.
