# Development loop

Status: railui 1.0 reloads `screens/*.json` while the app runs. Rust code,
custom actions, `schema.json`, migrations, and `Cargo.toml` need a restart.
This page records what the dev loop does now and evaluates fast-linker and
direct rebuild/replay candidates from Iron's dev loop.

## What reloads and what needs a restart

Verified in `crates/railui-cli/src/main.rs` (`cmd_dev`) and
`crates/railui-runtime/src/app.rs`; details are in
[hot-reload.md](hot-reload.md).

| Change | Behavior |
|---|---|
| `screens/*.json` | Reloads live without restarting; watcher polls about every 100 ms. |
| `schema.json` | Restart required. The running app shows `schema.json changed. Restart the app to apply schema changes.` and does not reload the schema or run migrations. |
| `migrations/*.sql` | Restart required; pending migrations run at startup or with `railui migrate`. |
| Rust code / custom actions / generated models | Restart required; `railui dev` runs `cargo run`, which rebuilds and relaunches the process. |
| `Cargo.toml` | Restart required. |

`railui dev` runs `railui generate` (models only), prints two startup lines,
and then runs `cargo run` in the project folder (or `cargo run --release` with
`--release`). The lines are flushed before Cargo starts:

```text
dev: screens/*.json reload live without restart.
dev: schema.json, migrations, Rust code, and Cargo.toml changes need a restart (stop and rerun `railui dev`).
```

Cargo exit codes pass through. Screen reload never invokes Cargo. Other
switches: `RAILUI_NO_WATCH=1`, `RAILUI_START_SCREEN=<id>`, and
`RAILUI_TRACE=1` (project-load, first-render, and reload-attempt timings on
standard error).
See [cli.md](cli.md) and [hot-reload.md](hot-reload.md).

## Fast-linker evaluation

**Verified on this host (2026-12-17):**

- Host: Linux 7.3.6 x86_64, 12 logical CPUs; `rustc`/`cargo` 1.100.1.
- No repo `.cargo/config.toml`, no `RUSTFLAGS`/linker overrides in the
  environment, and `cargo build -vv -p shop` passes no `-C linker` or
  `-C link-arg`. The build therefore uses rustc's default Linux path with GNU
  `ld` 2.47 (`cc`).
- `ld.gold` 1.16 is installed at `/usr/bin/ld.gold`.
- `mold`, `ld.lld`, `lld`, `sccache`, and `cargo-watch` are not in `PATH`.
- A bundled `rust-lld` exists under the rustup sysroot
  (`.../lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld`), but it is not
  wired into `PATH` or Cargo configuration here. `clang` is also not in
  `PATH`.

### Candidate linkers

| Candidate | Status here | Tradeoffs / recommendation |
|---|---|---|
| GNU `ld` (default) | Installed and used today. | Baseline. Keep as the default until a quieter A/B measurement shows a clear win. |
| GNU gold | Installed, measured below. | **Measured slower** and rustc warns: `the gold linker is deprecated and has known bugs with Rust`. Do not use. |
| `mold` | Not installed; no measurement. | Common fast-linker choice for Linux; any speedup for this GPUI app is **unverified** here. Test debug and release links before recommending it. |
| `lld` / `ld.lld` | Not in `PATH`; bundled `rust-lld` not configured. | Rustc's warning recommends LLD over gold. Speedup is **unverified** here; requires configuration and a real test on this dependency graph. |
| `sccache` | Not installed, not a linker. | Compilation cache, not a link-time fix; minimal expected benefit for repeated single-crate rebuilds. Not needed for 1.0. |

### Measured rebuild times (debug, `examples/shop`)

Measured with shell timestamps around the command on the host above while
other work was running (load average roughly 5.4–11.3). These are wall-clock
samples under shared load, not a quiet-machine benchmark. `touch` does not
change file contents; `sleep 1.1` ensures Cargo sees a fresh source mtime.

| Case | Exact command after setup | Samples | Median |
|---|---|---|---|
| Warm no-op build | `cargo build -p shop` | 329, 357, 365, 487, 560 ms | 365 ms |
| Warm type check | `cargo check -p shop` | 319, 321, 328, 334, 386 ms | 328 ms |
| Touch source, default GNU ld | `sleep 1.1; touch examples/shop/src/main.rs; cargo build -p shop` | 2937, 2985, 3136, 3269, 3270, 3287, 3391, 3844, 5142 ms | 3270 ms |
| Touch source, gold | `sleep 1.1; touch examples/shop/src/main.rs; cargo rustc -p shop -- -C link-arg=-fuse-ld=gold` | 19807, 20480, 22414, 23079 ms | 21447 ms |

All timed commands exited 0. The touch rebuild compiles and relinks only the
`shop` binary (869,278,832-byte debug binary); dependencies were already
warm. The gold flag was confirmed in `cargo rustc -vv` output. Gold relinked
about 6.6× slower than the default in this sample. The binary was relinked
with the default linker afterward. Release-link timings were not measured.

### How to test mold or lld properly

The flags below are candidates to measure, not configurations shipped by
railui:

1. Quick final-crate check without changing the whole workspace: after
   installing `mold`/`lld` and (if using `-fuse-ld` via `cc`) `clang`, run
   `sleep 1.1; touch examples/shop/src/main.rs; cargo rustc -p shop -- -C link-arg=-fuse-ld=lld`
   (or `-fuse-ld=mold`), and compare several samples against the default
   `cargo build -p shop` case above. This relinks only the final crate.
2. Whole-project configuration (`.cargo/config.toml`) changes rustflags
   fingerprints, so expect a one-time full dependency rebuild before useful
   numbers exist. A typical shape is:

   ```toml
   [target.x86_64-unknown-linux-gnu]
   linker = "clang"
   rustflags = ["-C", "link-arg=-fuse-ld=lld"]
   ```

   Verify the exact linker/toolchain on the machine; install a fast linker
   system-wide yourself rather than adding one to this repository by default.
3. Measure on a quiet host, separately for debug and `--release`, and include
   the first cold rebuild in any report so the one-time cost is visible.

## Direct rebuild/replay candidates

- **Current restart path (shipped, verified):** stop the app, rerun
  `railui dev`. Cargo's incremental build recompiles changed crates and
  relaunches the window; model generation is already part of `railui dev`.
  The startup lines state the restart boundary. No `cargo-watch` integration
  is needed or present.
- **Screen-only loop (shipped, verified):** edits to `screens/*.json` bypass
  Cargo entirely; the runtime reloads them in-process. Keep layout iteration
  on this path. See [hot-reload.md](hot-reload.md) and
  [performance.md](performance.md) for reload measurements.
- **Worker-generation hot swap (Iron pattern, not shipped):** building only
  actions into a worker `cdylib` and swapping an `Arc` generation while
  keeping the GPUI window and SQLite store alive is the main way to avoid a
  process restart for Rust changes. It needs stable C ABI/versioned JSON
  boundaries, unique artifact builds, in-flight tracking, and a deliberate
  loader. That is Phase 4 in [hot-reload.md](hot-reload.md), not part of 1.0;
  until it exists, direct rebuild/replay should keep the current restart
  messages rather than pretending Rust reloads.
- **Iron-style browser refresh / compiler error overlay (not applicable
  directly):** railui has no browser client; native error banners already
  cover screen reload failures, and Cargo prints compile errors to the
  terminal during restart.

**Recommendation:** keep the current GNU `ld` default and restart path for
1.0. Do not add a fast-linker config without a measured win; if linker time
becomes a bottleneck, benchmark `mold` and `lld` with the commands above on a
quiet machine (debug and release) and document the result. Prioritize screen
reload ergonomics and clear restart messages over a Rust action hot-swap
loader until that phase is scheduled.

## Verification performed

- Read `crates/railui-cli/src/main.rs`, `crates/railui-runtime/src/app.rs`,
  `crates/railui-runtime/src/lib.rs`, `docs/hot-reload.md`, `docs/cli.md`, and
  `docs/quickstart.md`.
- Ran linker/tool availability checks (`command -v` for `mold`, `lld`,
  `ld.lld`, `ld.gold`, `ld.bfd`, `sccache`, `cargo-watch`, `clang`; `rustc
  --print sysroot` plus sysroot `find` for `rust-lld`), `ld --version`,
  `ld.gold --version`, `rustup show`, and `cargo build -vv -p shop`.
- Ran the timed `cargo build`/`cargo check`/`cargo rustc` loops and restored
  the default-linked `shop` binary; all exited 0.
- **Not measured / unverified:** `mold` and `lld` link speed on this host;
  release linking; quiet-machine CPU isolation; macOS/Windows linkers.
