# Release and distribution

railui 1.0.0 is a Linux release built from source. There is no crates.io
publication, installer, auto-update, or network service.

## Build the release artifact

From the railui checkout:

```bash
scripts/release.sh
```

The script runs these checks unless `SKIP_CHECKS=1` is set:

1. `cargo fmt --all --check`
2. `cargo test --workspace`
3. `cargo build --release --workspace --bins --examples`
4. `python3 scripts/gen_third_party_notices.py` to refresh
   `THIRD_PARTY_NOTICES.md` from `Cargo.lock`

It then stages and writes:

```text
dist/railui-1.0.0-x86_64-linux.tar.gz
dist/railui-1.0.0-x86_64-linux.tar.gz.sha256
```

## Tarball layout

```text
railui-1.0.0-x86_64-linux/
  bin/
    railui                 CLI
    railui-studio          Studio builder binary
    shop                   prebuilt example binary (see caveat below)
  docs/                    all project documentation and screenshots
  share/railui/
    README.md
    crates/                railui-core, railui-data, railui-ui, railui-runtime
    templates/shop/        complete Posts example project source
  README.md
  LICENSE
  NOTICE
  THIRD_PARTY_NOTICES.md
  CHANGELOG.md
```

The framework crates are included because generated projects use a path
dependency on `crates/railui-runtime`. The build tools (`cargo`, rustc, system
GPUI/Vulkan development libraries) are still required to build a project.

## Use the extracted tarball

```bash
sha256sum -c railui-1.0.0-x86_64-linux.tar.gz.sha256
tar -xzf railui-1.0.0-x86_64-linux.tar.gz
cd railui-1.0.0-x86_64-linux

bin/railui --version
bin/railui new demo --framework-path "$PWD/share/railui"
cd demo
../bin/railui generate resource Post title:text:required:searchable published:boolean:default=false
../bin/railui dev
```

Always pass `--framework-path "$EXTRACT/share/railui"` on a machine other
than the build machine. Without it, `railui new` embeds the framework checkout
path that was compiled into the CLI when the release was built.

`railui studio` finds the sibling `bin/railui-studio` next to the `railui`
binary. Keep both files in `bin/`. The Cargo fallback used by a source
checkout is not available in the extracted tarball.

### Prebuilt `bin/shop` caveat

The prebuilt `bin/shop` was built in the railui workspace, so it reads project
files from the compile-time `examples/shop` folder in the build checkout. It
is a convenience sample on the build machine, not a portable standalone app.
To build an example that reads files from its own extracted folder, use the
bundled template:

```bash
railui build --project "$EXTRACT/share/railui/templates/shop" --release
"$EXTRACT/share/railui/templates/shop/target/release/shop"
```

Keep `share/railui/templates/shop` with that binary: generated apps read
`schema.json`, `screens/`, `migrations/`, and `railui.db` from the project
folder recorded at build time (`CARGO_MANIFEST_DIR`). Copying a binary away
from its project folder does not make a standalone app in 1.0.

## Release verification

Verified during the 2026-12-16 close-out on the Wayland test desktop:

- `dist/railui-1.0.0-x86_64-linux.tar.gz.sha256` verified with
  `sha256sum -c` (OK); the tarball extracted cleanly.
- Extracted `bin/railui --version` printed `railui 1.0.0`.
- `bin/railui new demo --framework-path "$EXTRACT/share/railui"`,
  `generate resource`, `doctor` before migrate (exit 0 and no `railui.db`
  created), `migrate`, and `doctor` after migrate all exited 0.
- `bin/railui build --project "$EXTRACT/demo"` exited 0, and the built demo
  opened a window in the smoke script and stayed alive for 2 seconds.
- Extracted `bin/railui-studio` opened a window on the studio demo fixture.
- Extracted `bin/shop` opened a window on the build machine and stayed alive
  for 2 seconds.
- Workspace formatting, 81 tests, warning-free `cargo check --workspace
  --all-targets`, release build, performance measurements, and screenshot
  review are recorded in [performance.md](performance.md),
  [visual-review.md](visual-review.md), and [ROADMAP.md](ROADMAP.md).

These checks do not publish, tag, or upload anything. They also do not prove
X11 behavior, IME/accessibility, scroll frame rate, or every interactive UI
path; see [limitations.md](limitations.md).
