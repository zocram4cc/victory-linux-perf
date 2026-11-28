# Helper 5: visual artefacts, triage and the layer's own bugs

Read `common.md` first. Your area: the known visual artefacts, from screen to cause.
- **Some come from passes the game still goes without** (untranslated 0x218 / 0x1c8 programs). For those, find which pass, and hand it to the helper whose area it is, through the owner.
- **Others come from the layer itself** (texture uploads, synchronisation between queues, memory limits, presentation). Those you fix: `crates/victory-gpu` outside the P.4 paths (`device.rs` native paths and `port.rs` belong to others).

## The artefacts reported by the owner (RX 7900 XT, Linux, GE-Proton11-14)

1. **The intro flickers** before the loading screen. It is in most runs, not all. It was there before any P.4 work (the original tree on Proton Experimental shows it too).
2. **Water flickers** a little, in the world.
3. **A shadow and a tree in the distance flicker** in some runs.
4. **Small black textures:**
   - one or two isolated ones near the house, seen with the settings `VICTORY_TEXTURE_MAX_DIM=2048` and `VICTORY_TEXTURE_ROOM_PERCENT=72` (the start script's defaults since the kroeeee merge);
   - more when walking away from the house.
5. **Objects appearing and vanishing**, and some turning black, away from the house. Helper 3 owns the culling chain. You check the other causes: texture streaming, LOD selection, resources not yet uploaded when a draw reads them.

## What to do, for each artefact

1. **Reproduce it on your machine.** Same save, same spot, several runs, and how often it shows. Say your GPU, driver and OS: an artefact seen only on one GPU points at the host side.
2. **Capture it** with the diagnostics build (`--features diagnostics`):
   - `VICTORY_CAPTURE=<folder>`: presented frames, at powers of two and at listed frames;
   - `VICTORY_CAPTURE_FRAMES=<n,…>`;
   - `VICTORY_CAPTURE_WORLD=1`: the first frames of the world;
   - `VICTORY_DUMP_TARGETS=1`: every target each pass of the listed frames writes, saved as PNG, plus `frame-<n>-ops.txt` with each draw, dispatch, copy and drop in order, with its shaders, targets and state.

   Find the **first pass whose output is wrong** (compare a good frame and a bad one, target by target, as `port1-black-picture.md` did).
3. **Look at the drops** in `frame-<n>-ops.txt`: "DROPPED …" lines, and the frame-rate line's "dropped N without a host pipeline". If the wrong pass, or the pass that should have written what it reads, is dropped, note its shaders and why. That one is a translation blocker: hand it on.
4. **If nothing is dropped and the pass still reads wrong data,** it is the layer. Typical suspects:
   - a texture read before its upload ended;
   - a copy between queues without a wait;
   - a placed texture whose memory another view rewrote (warnings "a texture picked by index changed after its upload with nothing to tell of it");
   - texture size limits (`VICTORY_TEXTURE_MAX_DIM`, `VICTORY_TEXTURE_ROOM_PERCENT`).

   **A/B the relevant switch** over several runs. Most of the layer's behaviour has one; read the start script and the log's lines.
5. **Fix what is the layer's:**
   - behind a switch where the change is not proven;
   - with the evidence: captures before and after, how often it showed before and after.

## Write it down

One file per artefact in `docs/royale/artefacts/`. Each says:
- what is seen and how often;
- the evidence (captures, ops lines);
- the cause, or the leads ruled out;
- the fix, or who it was handed to.

Write the dead ends too: they save the next person a day.

## Done means

For each artefact:
- the cause shown with captures;
- then either fixed in the layer, with runs before and after, or handed on as a named translation blocker (program, family, why it does not translate).
