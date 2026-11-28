# Helper 3: the culling chain (objects appearing and vanishing)

Read `common.md` first, then **`docs/royale/p4-house-bug.md` closely**: it is the history of this exact family. Your area is analysis and in-game checks. Where a fix belongs in someone else's files (the translator's proofs, lane masks, 0x1c8), write it up for them instead of making it.

## The problem

Away from Jason's house, objects appear and vanish while moving, and some turn black. That is the classic sign of GPU culling and LOD passes that run wrong or not at all.

The title's **GPU occlusion culling** is the 0x218 family **`0x33cb3490`**: 4 programs, `218_0000000f00a2d400`, `…a2e600`, `…a2f800`, `…a33700`. It:
- reads instances and meshes from structured buffers;
- tests each bounding box against a **depth pyramid** with `image_gather4_l` at four offsets (a 4×4 block);
- writes the list of visible objects and its counter.

It translates, but it is **kept off**. Turned on alone, half of Jason's house vanished: it reads a pyramid that **other passes build**, and those passes are not translated yet (some are 0x218 programs that do not translate, some may be 0x1c8 graphics passes).

## What to do

1. **Find the pyramid's builders.** The pyramid is one fixed view (heap slot 0x10e in the trace). Tools:
   - `VICTORY_NATIVE_DESC_TRACE=1`: which native programs bind which views;
   - `VICTORY_WATCH_RESOURCE=PYRAMID`: watches who writes the pyramid's resource;
   - the diagnostics build's `VICTORY_CAPTURE`, `VICTORY_CAPTURE_WORLD`, `VICTORY_DUMP_TARGETS`, `VICTORY_CAPTURE_FRAMES`: the frame's operations, `frame-<n>-ops.txt`, and every pass's targets. Find which passes write the pyramid's levels (successive half-size depth targets) and with which program.

   For each builder: is it 0x218, 0x1c8, or an ordinary pipeline? Does it translate (harness, `K_FULL_ERRORS=1`)? If not, why?
2. **Find the consumers.** Who reads the visible list and its counter: indirect draws, mesh dispatches? Are they ordinary pipelines (running today) or native ones (dropped)? A chain is only right when **all of it** runs.
3. **Write the chain down** in `docs/royale/p4-culling-chain.md`:
   - every program and pass from the depth buffer to the culled draws;
   - its status: runs, dropped, translates, blocked by what;
   - the shortest list of fixes that would make the whole chain run.

   Give each blocker to the helper whose area it is (see the table in `common.md`), through the owner.
4. **When the chain is complete,** test in game: the family and its builders on together, several runs, the same save, screenshots against plain runs at the house and while walking away from it (the spots where things pop).

   Also check the step this family needed from the start: its pyramid view comes through a heap the root signature flags place, now in the translator. With `VICTORY_NATIVE_DESC_TRACE=1` the view must be the pyramid (slot 0x10e), not another one.
5. **While at it, find other families with the same problem:** whole and translating, but reading resources that a dropped pass writes. A table of root signature → resources read → who writes them is the tool. It tells which families are safe to turn on, and which must wait for their producers.

## Done means

- the chain written down, with real evidence (traces, captures, offsets) for each link;
- the blockers handed out;
- an in-game verdict when the chain is complete.
