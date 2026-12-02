#!/bin/bash
# play.sh: ./run.sh play with the settings measured best on Linux (AMD, Proton). ./play.sh --help explains them.
root=$(dirname "$(readlink -f "$0")")
settings=(
  "CONSOLE=series-s|Series S: about 47 ms median in the camera sweep below"
  "VICTORY_OUTPUT=2560x1440|output size: the 1440p screen, upscaled by FidelityFX"
  "VICTORY_FFX_SCALE=0.5|render 1280x720 (the size Series S's memory pools hold)"
  "VICTORY_LEGACY_UI=1|menus laid out on the 4K stage and scaled to the output"
  "VICTORY_FIDELITYFX_HOST=1|PC FidelityFX upscaler (FSR 4.1 after ./setup.sh fsr4)"
  "VICTORY_UNIFIED_VRAM_MB=10240|MiB of title memory in VRAM (ReBAR)"
  "VICTORY_PHYSICAL_TO_CARD=1|card-only physical pages in VRAM (-1.8 ms)"
  "VICTORY_EARLY_ALL=1|pipelines prepared at creation: fewer hitches"
  "VICTORY_WINDOW=borderless|frameless, covers the primary screen"
  "VICTORY_KBM_PC=1|mouse look: the mouse turns the camera as in a PC game"
  "VICTORY_NATIVE_INPUT=0|run.sh's native keyboard and mouse mode off (mouse look needs it off)"
  "VICTORY_ONE_PAD=1|keyboard, mouse and any pad act as one pad (run.sh: one device each)"
)
usage() {
  cat <<'EOF'
Usage: ./play.sh [-h | --help] [VAR=value ...]

Starts the title with ./run.sh play and the settings below. Each VAR=value
argument is passed on after them, so it overrides a setting or adds one.
run.conf is read as for ./run.sh; the arguments win over it.

Options:
  -h, --help    print this help and exit

Settings:
EOF
  local s
  for s in "${settings[@]}"; do printf '  %-31s %s\n' "${s%%|*}" "${s#*|}"; done
  cat <<'EOF'

  VICTORY_FIDELITYFX_HOST needs ./setup.sh fsr4 once: FSR 4.1 then serves
  the title on RDNA 2 and newer; without it the console's upscaler runs
  translated.
  VICTORY_UNIFIED_VRAM_MB is sized for a 16 GB card; give less on smaller ones.

On by default in the runtime; =0 turns each off:
  VICTORY_QUAD_BRANCHES           quad-wide pixel shader branches under WQM
  VICTORY_PORT_HEAP               mimalloc heap above the title's addresses
  VICTORY_LAZY                    lazy mapping of the title's memory

Playing on a 2560x1440 screen:
  ./play.sh
      Series S rendering 1280x720, FSR 4 Performance to 2560x1440: about
      47 ms median while the camera turns through the open world, about
      the same as Series S at 1080p scaled by the window, sharper.
  ./play.sh VICTORY_OUTPUT=1920x1080 VICTORY_FFX_SCALE= VICTORY_LEGACY_UI=0
      Series S at 1080p (render 1280x720), scaled to the screen by the window.
  ./play.sh CONSOLE=series-x VICTORY_FFX_SCALE=
      Series X rendering 1706x960, its own upscaler to 1440p: about 60 ms
      median in the same sweep, the most detail (VICTORY_RENDER_SCALE=1.0:
      native 1440p, hardly slower; the frame waits on the title's processor
      work and on memory, not on pixels).
  Series S renders at most 1280x720 at 2560x1440: larger renders run a title
  memory pool sized for Series S out at load.

Frame times: RX 6900 XT, PCIe 3.0, Ryzen 7 5800X3D, open world, uncapped.

Examples:
  ./play.sh                               play with the settings above
  ./play.sh VICTORY_FRAME_INTERVAL_MS=33  30 fps cap, even pacing
  ./play.sh VICTORY_WINDOW=               framed window

The first start after a new build or driver checks the shader translations
and makes the pipelines again (a few minutes) before the menus.
EOF
}
for a in "$@"; do
  case "$a" in
    -h|--help) usage; exit 0;;
    *=*) ;;
    *) echo "play.sh: not VAR=value: $a (./play.sh --help)" >&2; exit 2;;
  esac
done
exec "$root/run.sh" play "${settings[@]%%|*}" "$@"
