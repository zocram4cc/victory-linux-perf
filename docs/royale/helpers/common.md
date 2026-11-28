# Helping with the translation: common brief (read first)

You are helping an ongoing project: running the Xbox Series build of Grand Theft Auto VI on PC through **VIctory**, a layer that translates the console's GPU work to Direct3D 12. On Linux it runs through vkd3d-proton under Proton.

The project owner works with Claude Code on branch `k7900` of the private repo `datingesp-hash/victory-royale-private`. Other helpers work in parallel, each on a different area (listed at the end). Stay inside yours.

## The mission in one paragraph

The game creates about 12,900 pipelines through two console-only device methods the layer did not implement:
- **0x218**: 2,680 compute programs;
- **0x1c8**: 10,206 graphics programs.

Each is **native AMD RDNA2 (GFX10) machine code** compiled for the console, plus metadata. Without them the game skips those passes. That causes objects popping in and out, black surfaces, and missing effects.

The translator (`crates/victory-shader`) rebuilds each program and translates its machine code to DXIL. The rule is **exact or refused**: where the code does something the translator cannot follow or prove, it refuses; it never guesses.

**State:**
- 0x218: **1,552 of 2,680 translate**; 13 whole families (228 programs) are checked in game and running.
- 0x1c8: not started.

## Read first, in this order

1. `docs/royale/NEXT.md`: the queue, the rules and the current assignments (who does what).
2. `README.md`, section 6: the P.4 translator log, step by step. Every change, why, and what it moved.
3. `docs/p4-native-compute.md` (public summary) and `docs/royale/p4-shortcuts.md`: every place that once rested on an assumption, and how it became a proof or a switch.
4. `docs/royale/p4-house-bug.md`: why only **whole families** may be turned on (the culling family broke the picture).
5. `docs/royale/port1-black-picture.md`: how a hard bug was found with data, not guesses. Read it for the method.
6. `docs/royale/diff-tests.md`: differential tests against the console compiler.

## Setup on your machine

- Clone the private repo and check out `k7900`. Work in a branch of your own: `git switch -c help/<your-topic>`.
- **Build and test:**
  ```sh
  cargo build --release -p victory-shader --examples
  cargo test --release -p victory-shader
  ```
  217 tests must pass.
- **The game binary** (Windows target, also used under Proton):
  ```sh
  cargo xwin build --release -p victory --target x86_64-pc-windows-msvc
  ```
  On Linux, start it with `linux/victory-proton.sh`; read the variables at its top (`GAME_EXE`, `VICTORY_GAME_DIR`, `PROTON`, `PREFIX`). On Windows, use `scripts/play.ps1`.
- **Your own dump of the programs** (once, from your own copy of the game). Start the game with `VICTORY_NATIVE_PSO_DUMP=<folder>` and play until you are in the world.
  - The folder fills with `218_<code address>/` and `1c8_<code address>/` directories (description, root signature and pieces).
  - The owner's dump has 2,680 `218_` and 10,206 `1c8_` directories. Compare your counts: if they differ, say so, because names in our lists (`bench/p4-*.txt`, `docs/p4-families.txt`) assume the same game version.
- **The offline harness** (no game needed):
  ```sh
  ./target/release/examples/p4_fspx <dump folder> --ok /tmp/ok.txt
  ```
  It prints "N of 2680 translate" and the blockers by reason, largest first.
  - One program: a folder holding one symlink to its directory, with `K_FULL_ERRORS=1` for the code offset of the failure.
  - `K_ROOT_FLAGS=bench/p4-root-flags.txt` gives the root signature flags collected in game.
- **Disassembly:**
  ```sh
  llvm-mc --disassemble -arch=amdgcn -mcpu=gfx1030 -show-encoding
  ```
  Feed it the code piece (`w5_*.bin` for 0x218).
- **Differential tests:** `scripts/diff-tests.sh`. They compile HLSL with the console compiler and with PC DXC, run both on the GPU and compare word for word. They need the console SDK's shader compiler: **only if you have your own legitimate access to it**. Never copy SDK files, headers, internal names or documentation text into the repo. If you don't have it, work from the dump; the owner runs the differential tests.
- **Keep memory bounded.** Run the harness under `ulimit -v 12000000`; an unbounded analysis once took a machine down.

## In-game checks on your machine

You may run the game to check your own change. Use the same save and spot each time: outside Jason's house. Compare screenshots with and without your change, over **several runs**, not one.

- Native programs: `VICTORY_NATIVE_COMPUTE=1 VICTORY_NATIVE_COMPUTE_ONLY=<list>` (a Windows path). `docs/p4-families.txt` is the list checked here.
- A family is "whole" when every program sharing its root signature (word 0 of the description) translates. Never turn on part of a family.
- Say your GPU and OS with any in-game result. The owner's: RX 7900 XT, Linux 7.3, GE-Proton11-14.

## Rules (strict)

- **Never write to the game folder.**
- **Never commit or push to `k7900`.** Push your branch `help/<topic>` to the private repo, or send a patch. The owner reviews, tests and merges.
- **Nothing public:** no PRs, issues or comments on other people's repositories.
- **Kill processes by pid**, never with `pkill -f` and a pattern that can match your own shell.
- **Real data and proofs, not assumptions.** Back every change with the console code that shows the pattern, plus one of:
  - a proof in the analysis;
  - a differential case;
  - an in-game A/B.

  An assumption may only exist behind a switch, documented in `docs/royale/p4-shortcuts.md`, and off by default unless proven.
- **No program may be lost.** Compare the harness's `--ok` list before and after: lost 0. A change that makes programs translate by hiding a hole is worse than none.
- Repository text and code comments in English, explained (the why, not only the what). Each commit message says what moved: the count before and after, and the tests.

## How to report (to the owner)

For each change or finding:
- the blocker or area, and the number of programs;
- two real example programs with the failing offsets;
- the console code involved;
- what it does;
- what you changed (file and function);
- proven or assumed;
- how it was verified (tests, differential cases, harness counts before and after, in-game runs);
- your branch name.

Keep it short and concrete.

## The areas (do not overlap)

| who | area | main files |
|---|---|---|
| earlier helper | lane masks, whole-wave sections, the EXEC masks of waterfall loops | `structure.rs`, `emit/wave.rs` |
| helper 1 | descriptor dwords that reach joins and EXEC restores (not waterfall loops) | `emit/lower.rs` proofs, `resource.rs` |
| helper 2 | 0x1c8: the graphics descriptions' format, rebuilding them into the existing native graphics path, an offline harness | `native.rs` (graphics), `device.rs` 0x1c8, a new example |
| helper 3 | the culling chain: the occlusion-culling family `0x33cb3490` and the programs that build the depth pyramid it reads (objects appearing and vanishing) | analysis and in-game checks; fixes proposed to the owner of each file |
| helper 4 | verification: soundness review of recent steps, tests, small blockers | tests, small fixes in `emit/lower.rs` |
| helper 5 | visual artefacts (intro, water and shadow flicker, black textures, pop-in causes other than culling): triage with captures, fixes in the layer | `crates/victory-gpu` outside the P.4 and port-1 paths; `docs/royale/artefacts/` |
| helper 6 | 0x1c8 code: the graphics stages' instructions and shapes the translator does not handle yet (with helper 2 on the 0x1c8 front) | `crates/victory-shader/src/emit/` graphics lowering; `docs/royale/p4-1c8-code.md` |
| helper 7 | the primitive shader stage (NGG, 70 % of 0x1c8): stage data, mapping to a host mesh shader | `native.rs` (merged-stage data), `emit` (primitive stage); `docs/royale/p4-1c8-primitive.md` |

If your work needs a change in someone else's files, say so in your report instead of making it.
