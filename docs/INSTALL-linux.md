# Install and run on Linux

This page installs the VIctory runtime on Linux and runs your own Xbox Series dump with it. The repository ships no game files. You bring the dump.

The steps are the same on every distro. Only step 2 differs: use the block for your distro. Run commands from the repository root unless a step says otherwise. Run the scripts as your normal user. They call `sudo` only for two optional, non-interactive actions.

The short version, after steps 1 to 5:

```sh
./setup.sh
./run.sh shaders
./play.sh
```

## 1. Requirements

- An AMD GPU. The runtime uses a patched Mesa RADV driver that the scripts build. NVIDIA is not supported.
- Resizable BAR on. In the BIOS it is called "Resizable BAR" or "Above 4G Decoding". The README lists it as a prerequisite. The scripts do not check it.
- Your dump: a folder that contains `game_scarlett_master.exe` (for play) and `shaders.rpf` (for the shader step).
- Internet access during setup: GitHub (including raw.githubusercontent.com), gitlab.freedesktop.org, PyPI, crates.io, and the Windows SDK that xwin downloads. gitlab.winehq.org is needed only without Proton.
- Several GB of disk: `deps/` takes about 1.6 GB without the Windows SDK, and `target/` comes on top of that.

## 2. Install packages

`setup.sh` checks for the commands it needs before it does anything. If one is missing, it stops with `install first: <names>`.

### Debian 13 or Ubuntu 24.04

```sh
sudo apt update
sudo apt install \
  git curl unzip tar xz-utils gzip sudo util-linux systemd \
  python3 python3-venv ninja-build make flex bison pkg-config build-essential \
  glslang-tools llvm lld clang-tools-18 wine64-tools \
  mingw-w64 binutils-mingw-w64-x86-64
sudo apt install \
  libdrm-dev libwayland-dev libwayland-bin wayland-protocols \
  libxcb1-dev libxcb-randr0-dev libxcb-keysyms1-dev libx11-xcb-dev \
  libxcb-dri3-dev libxcb-present-dev libxcb-shm0-dev libxcb-sync-dev libxcb-xfixes0-dev \
  libxshmfence-dev libxrandr-dev libexpat1-dev zlib1g-dev libzstd-dev \
  libudev-dev libelf-dev libdisplay-info-dev
```

The second command holds the libraries Mesa's configure looks for. On other releases, run `apt search --names-only '^clang-tools-[0-9]+$'` and install the newest one in place of `clang-tools-18`.

Debian and Ubuntu do not put `clang-cl` or `widl` on `PATH`. `clang-cl` is under `/usr/lib/llvm-NN/bin/` and `widl` is under `/usr/lib/wine/`. The scripts call both by plain name, so link them once:

```sh
sudo ln -sf "$(ls -d /usr/lib/llvm-*/bin/clang-cl | sort -V | tail -1)" /usr/local/bin/clang-cl
sudo ln -sf /usr/lib/wine/widl /usr/local/bin/widl
```

Debian 13 only: if `x86_64-w64-mingw32-gcc` is still missing after the install, run `sudo apt install gcc-mingw-w64-bootstrap`. On Debian 13 that package provides both the mingw gcc and g++.

### Fedora

```sh
sudo dnf install \
  git curl unzip tar xz gzip sudo util-linux systemd \
  python3 ninja-build make flex bison pkgconf-pkg-config gcc gcc-c++ \
  glslang clang lld llvm \
  mingw64-gcc mingw64-gcc-c++ mingw64-binutils wine-devel \
  libdrm-devel wayland-devel wayland-protocols-devel libxcb-devel \
  xcb-util-keysyms-devel libX11-devel libxshmfence-devel libXrandr-devel \
  expat-devel zlib-devel libzstd-devel systemd-devel elfutils-libelf-devel \
  libdisplay-info-devel
```

Only `wine-devel` was checked against the Fedora package index. If dnf reports a name as missing, ask dnf which package owns the file:

```sh
dnf provides '*/clang-cl'
dnf provides '*/lld-link'
dnf provides '*/llvm-lib'
dnf provides '*/widl'
```

### Arch

```sh
sudo pacman -S --needed \
  git curl unzip tar xz gzip sudo util-linux systemd diffutils gawk coreutils \
  python ninja make flex bison base-devel pkgconf \
  glslang clang lld llvm mingw-w64-gcc mingw-w64-binutils mingw-w64-tools wine \
  libdrm wayland wayland-protocols libxcb xcb-util-keysyms libx11 libxshmfence libxrandr \
  expat zlib zstd libdisplay-info libelf
```

`wine` is in the list because `setup.sh` requires `widl` even when you use Proton. If plain `wine` does not provide `widl` on your system, `wine-staging` does.

## 3. Install Rust

Use rustup, not your distro's cargo. The pinned toolchain in `rust-toolchain.toml` only applies through rustup.

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
. "$HOME/.cargo/env"
which cargo rustup
```

Both paths must be under `~/.cargo/bin`. If `which cargo` prints `/usr/bin/cargo`, put `~/.cargo/bin` first in `PATH` and open a new shell.

The first `cargo` run inside the repository installs Rust 1.98.1 with the `x86_64-pc-windows-msvc` target, rustfmt and clippy. You don't need `rustup target add`.

Optional: `cargo install cargo-xwin`. No script uses it. `build.sh` calls `clang-cl` and `lld-link` directly against the SDK that `setup.sh sdk` unpacks.

## 4. Get the repository

```sh
git clone <repo-url> victory
cd victory
```

Stay on the `main` branch.

## 5. Point run.conf at your dump

```sh
echo 'GAME=<absolute path to your dump folder>' > run.conf
```

Replace the placeholder by editing the file.

- Use an absolute path. The launcher turns it into a Wine `Z:` path.
- Quote paths with spaces, for example `GAME="$HOME/my dumps/title"`. `run.conf` is read by bash, so `$HOME` expands.
- `setup.sh` and `run.sh` both read `run.conf`. It is git-ignored.
- Keep the dump outside the repository. The example config and `.gitignore` both say so.
- Other settings that go here: `PROTON=` (step 9), `CONSOLE=series-s`, and any `VICTORY_*` variable.
- You don't need `victory.toml` on Linux. `run.sh` sets the same paths as environment variables.

## 6. Build

```sh
./setup.sh
```

With no arguments it runs `sdk dlls mesa vkd3d wine prefix victory`, in that order. Run one step with `./setup.sh <step>`. You can re-run steps.

- `sdk`: unpacks the Windows SDK and CRT into `deps/msvc` with xwin 0.10.0. The cross build needs them.
- `dlls`: DXC 1.9.2609 (`dxcompiler.dll`, `dxil.dll`), `dxgi.dll` from DXVK 3.1.1, and `d3dcompiler_47.dll`. Each download is checked against a pinned SHA-256.
- `mesa`: Mesa 26.3.1 with `patches/mesa.patch`, built with meson as the AMD Vulkan driver (RADV) only, installed into `deps/mesa-inst`. This is one of the two long compiles (about 800 build steps).
- `vkd3d`: vkd3d-proton at a pinned commit with `patches/vkd3d.patch`, cross-built with mingw-w64.
- `wine`: does nothing when Proton is found. Without Proton, it builds a patched `wineserver` from the Wine source tag that matches `wine --version`. If the patch does not apply, it falls back to the system `wineserver`.
- `prefix`: creates the Wine prefix in `local/prefix` if it is missing, then copies the D3D12, DXGI and d3dcompiler DLLs into it.
- `victory`: runs `build.sh`, which runs `cargo build --release --locked`. The output is `target/x86_64-pc-windows-msvc/release/victory.exe`.

Setup logs go to `deps/<name>.log`.

The other long compile is `victory`. The release profile uses thin LTO and one codegen unit (see `Cargo.toml`). `build.sh` stops cargo after 1800 seconds by default. To allow more:

```sh
BUILD_TIMEOUT=5400 ./setup.sh victory
```

`build.sh` also limits cargo's memory to 40% of RAM (`MEM_HIGH`) and 45% (`MEM_MAX`). Give these as systemd sizes with a unit, for example `MEM_MAX=20000M`. For a faster build without LTO, use `PROFILE=diag ./build.sh`. That profile also enables the diagnostics feature. `run.sh` uses the release binary when it exists and falls back to diag.

## 7. Shaders, then play

```sh
./run.sh shaders
./play.sh
```

After your first play session:

```sh
./run.sh warm
```

- `shaders` translates the shaders in `shaders.rpf`. The README says to do this before the first play, to avoid stutter from shader compiles during play. The scripts don't say how long it takes. This is the long first run.
- `./play.sh` runs `./run.sh play` with the recommended settings: Series S rendering 1280x720, the PC's FidelityFX upscaler to 2560x1440 (FSR 4.1 after `./setup.sh fsr4`, step 8) and a borderless window among them. `./play.sh --help` lists each with its reason, and the other choices for a 1440p screen; `VAR=value` arguments override them (`./play.sh VICTORY_FRAME_INTERVAL_MS=33` for a 30 fps cap).
- `./run.sh play` alone starts the game with the runtime's own defaults: `--console series-x`, or the value of `CONSOLE`. It first prints `Runtime: <path> | Binary: <exe>`. The path should be a Proton directory.
- `warm` compiles the recorded host pipelines so later launches hitch less (README).
- Settings on the command line override run.conf: `./run.sh play VICTORY_FSR_4K=performance`.
- `VICTORY_NAN_GUARD` and `VICTORY_EARLY_DEPTH` change the translated shaders: use the same values for `shaders`, `warm` and `play`.
- Saves go to `local/data`. Derived data goes to `local/cache`. The Mesa and vkd3d shader caches go to `local/mesa-cache` and `local/vkd3d-cache`.
- Output also goes to `local/run/<mode>-<time>.log`, unless you redirect stdout to a file. `local/run/last.log` points at the newest log.

## 8. Optional: FSR 4

```sh
./setup.sh fsr4
./run.sh play VICTORY_FSR_4K=performance
```

Use `balanced` or `quality` instead of `performance` if you prefer.

`fsr4` downloads the FidelityFX 2.4.0 upscaler DLL and an AMD driver component. Both are checked against pinned hashes. It also needs `amdxc64.dll` from a Proton install. It looks in Steam's `steamapps/common`. To choose the Proton yourself, run `PROTON=<proton dir> ./setup.sh fsr4`. With it, `./run.sh` sets `FSR4_UPGRADE=1`, and FSR 4.1 serves the title on RDNA 2 and newer (`./play.sh` uses it). The launcher keeps frame generation off.

## 9. Proton or system Wine

`env.sh` chooses the runtime in this order:

1. `PROTON=<dir>` from run.conf, if `<dir>/files/bin/wine` exists.
2. The first of these that contains `files/bin/wine`:
   - `/usr/share/steam/compatibilitytools.d/proton-cachyos-slr`
   - `~/.local/share/Steam/compatibilitytools.d/GE-Proton*`
   - `~/.local/share/Steam/steamapps/common/Proton - Experimental`
   - `~/.local/share/Steam/steamapps/common/Proton*`
3. Otherwise `wine` and `wineserver` from `PATH`.

Notes:

- `PROTON` takes the install directory, the one that contains `files/`. It does not take the `proton` script.
- `USE_SYSTEM_WINE=1` in run.conf skips steps 1 and 2.
- The scripts never download Proton. Install Proton - Experimental through Steam, or unpack GE-Proton into `~/.local/share/Steam/compatibilitytools.d/`.
- The README recommends Proton over system Wine.
- With system Wine, `./setup.sh wine` builds the patched `wineserver`. `tools/play-wine.sh` bind-mounts it over `wineserver` inside the launcher's private mount namespace. If your system Wine changes version, the launcher asks you to run `./setup.sh wine` again.

## 10. GPU and system notes

- The game uses the Mesa built in step 6, not your system Mesa. `env.sh` points `VK_DRIVER_FILES` at it. How the patched driver shares the title's memory with the card: [unified-memory.md](unified-memory.md).
- Memory: the launcher caps the game at `MemAvailable` minus `KEEP_FREE` (8192 MiB by default). `shaders` and `warm` refuse to start unless at least 2048 MiB remains after that reserve. In practice that means about 10 GiB available. `play` starts anyway, with a 2 GiB cap.
- PCIe: the scripts do no link-speed check. They set the runtime power control of AMD display devices to `on`, so the GPU is not runtime-suspended. That needs passwordless `sudo`. Without it, the step is skipped silently.
- systemd: `run.sh` and `build.sh` start their work with `systemd-run --user --scope`. You need a running systemd user session. `systemctl --user status` should answer.
- The game runs under `unshare -rnm`, in its own user, mount and network namespaces. It has no network access.

## 11. Troubleshooting

These messages come from the scripts.

- `install first: <names>` (setup.sh). A command is missing from `PATH`. Install it from step 2. On Debian and Ubuntu, `clang-cl` and `widl` need the links from step 2. `cargo` and `rustup` must be on `PATH` from `~/.cargo/bin` (step 3).
- `no sdk: run <repo>/setup.sh sdk` (build.sh). Run `./setup.sh sdk`.
- `no game: write GAME=... in <repo>/run.conf` (run.sh). Do step 5.
- `not built yet: run <repo>/setup.sh` (run.sh). `victory.exe` or the Mesa ICD file is missing. Run `./setup.sh` and read the errors.
- A failed step prints the last 30 lines of its log. The logs are `deps/mesa.log`, `deps/vkd3d.log` and `deps/wineserver.log`.
- `deps/<name> has changes the patch does not`. Someone edited the checkout under `deps/`. Keep those edits with `tools/patch.sh <name>`, or throw them away with `rm -rf deps/<name>` and run the step again.
- `<url> is not the file expected`. A download failed its SHA-256 check. Run the step again. If it fails the same way, the upstream file no longer matches the hash pinned in `setup.sh`.
- `amdxc64.dll comes from proton`. See step 8.
- `not enough free memory: <N> MiB available` (shaders, warm). See step 10.
- `the system wine changed: run <repo>/setup.sh wine` (tools/play-wine.sh). Run `./setup.sh wine`.
- Low FPS. Check that the `Runtime:` line names Proton, that the binary is the release build, that Resizable BAR is on, and that the shaders were translated with the same settings you play with.

Not from the scripts: if `systemd-run` or `unshare` fails, check `systemctl --user status` and `unshare -rn true`. On Ubuntu 24.04 and later, AppArmor can block unprivileged user namespaces, which makes `unshare -rn true` fail. The setting to look at is `sysctl kernel.apparmor_restrict_unprivileged_userns`.

## 12. What is not checked

- This page was written from the scripts and the README. It has not been run end to end.
- Checked against package contents indexes: the apt package names and file locations for Debian 13 and Ubuntu 24.04, except as listed below. Checked against the Arch sync database: every Arch package name in step 2.
- Not checked: the other `-dev` names on Debian and Ubuntu, the standard tool names one by one, `llvm-lib` on Ubuntu, `binutils-mingw-w64-x86-64` on Ubuntu, the `mingw-w64` metapackage on Debian 13, and every Fedora name except `wine-devel`. If apt says a package does not exist, search with `apt search <word>`.
- When this page and the scripts disagree, the scripts are right.
