# macOS and Windows support review

Reviewed on 2026-12-17 for the roadmap candidate "macOS and Windows review".
This is a static review, not a port; it does not claim that any macOS or Windows
build works. Labels: **verified** means observed in workspace files or commands
on this machine; **estimate** means judged from code structure; **unverified**
means it needs a real platform build or session test.

## Current status

- **verified:** railui 1.0 is Linux-only. [limitations.md](limitations.md) says
  there are no macOS or Windows builds, and [release.md](release.md) documents
  only Linux x86_64 tarballs and checksums.
- **verified:** Wayland is the primary tested Linux session. X11 is enabled
  and now passes an isolated Xwayland smoke (`scripts/x11_smoke.py`) and Studio
  X11 pointer captures; a full native Xorg desktop session is still unverified.
  This review does not claim macOS or Windows X11/Wayland analogs.
- **verified:** the build host is Linux x86_64 (`uname -a`). `rustup target
  list --installed` lists `x86_64-unknown-linux-gnu` and
  `x86_64-pc-windows-gnu`, but no Windows linker (`x86_64-w64-mingw32-gcc`),
  Wine, or macOS toolchain is present (`command -v` returned nothing).

## What the workspace shows

- **verified:** [railui-ui/Cargo.toml](../crates/railui-ui/Cargo.toml) enables
  `gpui_platform` features `font-kit`, `wayland`, and `x11` only. All GPUI use
  is routed through `railui-ui` ([architecture.md](architecture.md)).
- **verified:** [Cargo.lock](../Cargo.lock) contains entries for
  `gpui_platform_macos`, `gpui_platform_windows`, `gpui_platform_apple`,
  `gpui_renderer_d3d11`, `gpui_renderer_wgpu`, and `wgpu` Apple/Windows
  dependency crates. The lock graph therefore knows about those platforms.
- **estimate:** the pinned GPUI 0.3.0 platform crates still need the correct
  feature selection and renderer wiring for macOS and Windows. The current
  Linux feature list is not evidence that a macOS/Windows window or GPU surface
  initializes.
- **verified:** no `cfg(target_os)`, `cfg(unix)`, `cfg(windows)`, or
  `target_family` branches were found in `crates/` or `examples/` Rust or
  manifest files (`grep` search). Most paths use `std::path`; SQLite is bundled
  through `rusqlite`; the data layer has no Linux-only API in view.
- **estimate:** that is a good portability starting point, but it does not
  replace compiling and running the GPUI layer and window lifecycle on each
  platform.
- **verified:** [release.sh](../scripts/release.sh) is Bash and uses
  `uname -m`, `chmod 755`, `cp -a`, `tar`, `sha256sum`, and Linux artifact names.
  [smoke_ui.sh](../scripts/smoke_ui.sh) is Bash and uses `kill` and Wayland's
  `grim` for optional screenshots.
- **verified:** [railui-cli/src/main.rs](../crates/railui-cli/src/main.rs)
  launches the Studio helper by the literal file name `railui-studio`.
  On Windows, executable suffix handling (`.exe`) would be needed for that
  sibling lookup and release layout.
- **estimate:** [railui-core/src/files.rs](../crates/railui-core/src/files.rs)
  writes a sibling temp file and calls `fs::rename` over the target. This is the
  usual POSIX atomic replace pattern; Windows rename/replace behavior and open
  file sharing need a real test before relying on it for Studio saves.
- **unverified:** file locking and WAL behavior in `railui-data`, font
  discovery and fallback, input/IME behavior, clipboard, high-DPI scaling,
  accessibility, and GPU presentation on Metal, D3D11, or Vulkan on those OSes.
- **verified:** [README.md](../README.md) lists Linux desktop (Wayland or X11)
  and Linux GPUI build dependencies. There is no macOS `.app` bundle, Windows
  installer, code signing, notarization, or platform CI in the repository.
  [gen_third_party_notices.py](../scripts/gen_third_party_notices.py) and the
  Rust workspace itself are not Linux-only by inspection (**estimate**), but
  the release and smoke tooling around them is.

## What macOS support would need

1. **needed (unverified):** select and verify the GPUI 0.3.0 macOS backend and
   renderer features in `railui-ui`, then compile and open runtime, Studio, and
   the example apps on a real macOS machine. Whether the pinned GPUI release
   and `gpui-component` inputs behave without source changes is unknown.
2. **needed (unverified):** package a `.app` bundle or documented binary
   layout with architecture support and a helper path for `railui-studio`; add
   code signing and notarization for distribution. `railui-studio` discovery
   and any Unix shell scripts need macOS checks (**estimate**).
3. **needed (unverified):** check menu/keyboard conventions, fonts, window
   activation, GPU/Metal presentation, file dialogs (none in 1.0), and input
   methods.
4. **needed (unverified):** run the workspace tests, release checks, and live
   window smoke tests on a real macOS runner. The current Linux host cannot do
   this.

## What Windows support would need

1. **needed (unverified):** add a Windows linker/toolchain and choose the GPUI
   Windows backend feature set (D3D11 or wgpu path), then compile the workspace.
   Whether pinned GPUI 0.3.0 and `gpui-component` build and run without changes
   is unknown.
2. **needed (unverified):** fix sibling executable lookup in the CLI for
   `railui-studio.exe` and plan `.exe` names in release packaging. Child
   process launch, `--framework-path` path handling, and generated project
   build paths should be checked on Windows (**estimate**).
3. **needed (unverified):** replace or supplement Bash release and smoke
   scripts with a Windows-capable pipeline; add an installer or zip layout and
   signing. Atomic save/replace semantics alongside SQLite files, Windows file
   sharing, font rendering, input, IME, and DPI behavior are untested.
4. **needed (unverified):** run the workspace tests and live window smoke checks
   on a real Windows runner with a GPU and desktop session.

## Recommendation

Keep Linux-first and do not advertise macOS or Windows as supported in 1.x.
Finish the remaining Linux verification work (IME/non-Latin input, accessible
keyboard workflows, a real-desktop X11 pass) and keep platform-specific
assumptions at the edges:
GPUI stays behind `railui-ui`, core/data stay free of OS branches, and release
tooling stays clearly marked Linux. Revisit macOS or Windows only if user
demand and a real test machine/CI runner exist. The first spike should be a
compile plus window smoke test of the pinned GPUI backend on each OS, because
that is the largest **unverified** risk. See the candidate list in
[ROADMAP.md](ROADMAP.md) and the Linux limits in [limitations.md](limitations.md).

## Verification performed

- Read `Cargo.toml`, workspace manifests, `railui-ui` platform features,
  `railui-cli/src/main.rs`, `railui-core/src/files.rs`, `scripts/release.sh`,
  `scripts/smoke_ui.sh`, `scripts/gen_third_party_notices.py`, `README.md`,
  `docs/limitations.md`, `docs/architecture.md`, and `docs/release.md`.
- Ran `uname -a`, `rustup target list --installed`, and `command -v` for a
  MinGW compiler and Wine; no macOS or Windows toolchain was available.
- Searched `Cargo.lock` for GPUI platform crates and `crates/` and `examples/`
  for OS-conditional compilation branches; checked all local links resolve.
- **Not done:** no macOS or Windows compile, runtime launch, input, packaging,
  or performance test. All such claims above are labeled **unverified** or
  **estimate**.
