# 05 — Quality and release plan for railui 1.0

Labels: **verified** = checked against a workspace file, source tree, or command output; **decision** = fixed or proposed here; **estimate** = unmeasured sizing or guess.

## 1.0 scope

railui 1.0 is a Linux-first native desktop framework for single-user CRUD apps. It includes:

- `railui-core`: schema, field validation, screen documents, grid edit rules.
- `railui-data`: local SQLite storage, migrations, CRUD, validation, FTS5 search, sort, paging.
- `railui-codegen`: project scaffold and resource generator.
- `railui-ui`: pinned GPUI wrapper, widgets, and the screen renderer.
- `railui-runtime`: app shell for a project folder with CRUD actions and screen-file reload.
- `railui-studio`: separate freeform drag-and-drop builder binary.
- `railui-cli`: `new`, `generate resource`, `dev`, `studio`, `migrate`, `build`, `doctor`, `bench`.
- `examples/shop`: generated example kept in the workspace.
- Documentation, licence notices, performance evidence, and a Linux release artifact.

**Out of scope for 1.0 (decision):** Windows and macOS releases, multi-user or networked apps, auth, sync, relations/foreign keys, plugins, auto-update, migrations for field edits (only generated new-resource migrations), and crates.io publishing.

**Done criteria (decision).** All boxes need retained command output:

| ID | Criterion | Evidence |
|---|---|---|
| D1 | Workspace compiles and all unit/integration tests pass | `cargo test --workspace` and `cargo build --workspace` exit 0 |
| D2 | CLI walkthrough works end to end | `railui new`, `generate resource`, `migrate`, and test commands exit 0 in a temp directory |
| D3 | Generated example builds from generated code | `cargo build -p shop` exits 0; temp-generated project also builds |
| D4 | Data layer meets CRUD/search/validation acceptance | `railui-data` tests and `railui bench --rows 100000` output |
| D5 | Runtime and studio compile and launch on this Wayland desktop | smoke script starts each binary, sees a window-open log line, and exits cleanly |
| D6 | Performance targets are measured and recorded honestly | `docs/performance.md` has method, host, raw samples, pass/fail, and unverified items |
| D7 | Documentation set exists and matches real commands | docs review against this plan |
| D8 | Licence and attribution files are present | `LICENSE`, `NOTICE`, `docs/licensing.md`; adapted code has notices |
| D9 | Final tree passes one focused close-out check | final build, tests, CLI smoke, example launch, release build |
| D10 | Known limitations are published | `docs/limitations.md` matches the list here |

A missed performance target is not hidden. It is recorded as a miss with numbers. A visual complaint from the screenshot review blocks 1.0 even if every automated test passes.

## Design

### Test matrix (decision)

| Crate / target | Tests to require | Check command | Environment limit |
|---|---|---|---|
| `railui-core` | serde round-trips, schema validation, field validation, default labels, screen validation, min sizes, clamp/move/resize rules | `cargo test -p railui-core` | None; pure Rust |
| `railui-data` | temp SQLite DB; migrations; insert/get/update/delete; required/unique/type errors; FTS5 search; sort; page/count; 100k fixture | `cargo test -p railui-data`; `cargo run --release -p railui-cli -- bench --rows 100000` | Query timing is verifiable here; UI path is separate |
| `railui-codegen` | `new` tree, resource generation, deterministic output, no overwrite, generated files compile | `cargo test -p railui-codegen` | Full generated-project compile runs in CLI/e2e card |
| `railui-ui` | widget helpers, grid-to-pixel layout math, action dispatch helpers; GPUI compile tests | `cargo test -p railui-ui`; `cargo check -p railui-ui` | Visual look and GPU rendering are not unit-testable |
| `railui-runtime` | pure app-state transitions (screen load, query edit, save, delete, reload); startup log | `cargo test -p railui-runtime`; smoke script | Text input, focus, mouse clicks need real UI/manual checks |
| `railui-studio` | pure `StudioState`: select, add, drag, resize, clamp, delete, duplicate, undo/redo, dirty/save, JSON round-trip | `cargo test -p railui-studio`; smoke script | Drag feel and inspector layout need real UI/manual checks |
| `railui-cli` | binary e2e: help, `new`, `generate resource`, repeat generate, `migrate`, `doctor`, bad usage exit codes, `bench`; spawn with `Command::new(env!("CARGO_BIN_EXE_railui"))` | `cargo test -p railui-cli` | Cargo subprocess tests can be slow; keep generated-project compile to one test |
| `examples/shop` | generated project builds and starts; list loads sample rows | `cargo build -p shop`; smoke script | Visual quality not proven by launch |
| Workspace | formatting, tests, release build, docs links/commands | `cargo fmt --all --check`; `cargo test --workspace`; `cargo build --release --workspace` | Full clippy is optional unless cheap; do not gate 1.0 on unavailable tools |

**UI run smoke (decision).** `scripts/smoke_ui.sh <bin> [args]` starts the binary on the current Wayland session, captures stdout/stderr, waits for a `railui: window opened` line (or equivalent), checks the process is alive for 2 seconds, optionally saves a `grim` screenshot to `target/smoke/`, then sends SIGTERM. `grim` is available here (**verified** from earlier environment check). A green smoke run proves only that the binary builds, opens a window, and does not crash on startup. It does **not** prove layout, contrast, clipping, text shaping, focus behaviour, or scroll smoothness.

**Manual visual checklist (decision).** A human or reviewing agent must inspect screenshots of the runtime list, edit form, validation error, empty state, and studio with a selected node. Check text clipping, overlap, alignment, contrast, input focus, table rows, studio handles, resize, save, and undo. Record the result in `docs/performance.md` or `docs/visual-review.md`. If no one views the UI, state clearly that visuals are unverified.

**Documentation set (decision).**

- `README.md` — what railui is, install/build, 5-minute quickstart, links.
- `docs/quickstart.md` — new project, generate resource, dev run, studio edit, build.
- `docs/schema-format.md` — field types, flags, defaults, naming, JSON examples.
- `docs/screen-format.md` — grid, node kinds, min sizes, actions, screen kinds.
- `docs/cli.md` — every command, arguments, exit codes, examples.
- `docs/studio.md` — palette, canvas, inspector, drag/resize, undo/redo, save, eject.
- `docs/actions.md` — built-in actions, custom Rust action registry, missing-action behaviour.
- `docs/architecture.md` — crate map, data flow, project layout, hot reload, GPUI pin.
- `docs/performance.md` — method, host, raw samples, pass/partial/unverified labels.
- `docs/visual-review.md` — screenshots list and review notes, or an explicit unverified note.
- `docs/limitations.md` — 1.0 limits and known gaps.
- `docs/licensing.md`, `NOTICE`, `THIRD_PARTY_NOTICES.md`, `LICENSE`.
- `docs/ROADMAP.md` and `CHANGELOG.md` — 1.0 scope and shipped changes.

### Honest performance measurement (decision)

Fix one reference setup: this Linux machine, Wayland session, release build, app window at one fixed size, fresh process per run. Record kernel, CPU/GPU, compositor, and build profile in `docs/performance.md`. Record raw samples, not only averages.

| Target | What to measure | Method here | What cannot be claimed |
|---|---|---|---|
| Cold start under 300 ms | process spawn to runtime's first rendered screen log line | wrapper records Instant before spawn; app logs ms since process start at first render; 10 runs; report median and range | True cold page-cache and true GPU-present timing are not available without privileged cache dropping and frame instrumentation. Label it **warm start** unless measured another way. |
| Idle memory under 100 MB | RSS and PSS after launch + 5 s idle on the list screen | read `/proc/<pid>/status` (`VmRSS`) and `/proc/<pid>/smaps_rollup` (`Pss`); report both | Does not cover long sessions or huge data in memory |
| Search 100k rows under 50 ms | FTS5 list query time over 100,000 generated rows | `railui bench --rows 100000 --queries 30` measures `Repository::list` in release; report median/p95 | Keystroke-to-pixel latency is unverified unless the UI logs request-start to render-complete timings. Data-layer number must be labelled separately. |
| Scroll at 60 fps minimum | smooth scroll of the 100k-row table | no reliable frame-timing harness in this environment; observe in real session and record as unverified unless a frame counter is built | Compile/launch and unit tests do not prove frame rate |
| Save edit under 30 ms | update statement plus commit to visible confirmation | data layer: bench update/commit in release; UI: log save-start to confirmation if instrumented, else mark UI path unverified | Disk fsync and full UI latency differ from the data-layer number |
| Screen file reload under 200 ms | file write to runtime reload log line | test `ReloadWatcher` with temp file; poll interval must be ≤100 ms or use a notify watcher; measure 10 trials from write to callback/log | Production screen repaint after reload is unverified unless logged and observed |

Rules: use release builds for performance; never mix debug numbers into targets; label each result **verified**, **partial**, or **unverified**. Do not claim a speedup or target pass from a single informal run.

## Contracts

- **CLI exit codes:** `0` success; `1` user/source error; `2` usage error; `3` environment/IO error. `--help` and `--version` exit 0. Errors go to stderr with a stable message prefix; JSON output only where documented (`bench`, `doctor` optional).
- **Smoke marker:** binaries print `railui: window opened` to stdout or stderr once after the window opens when `RAILUI_SMOKE=1` is set. This is for smoke checks only and must not spam normal runs.
- **Bench output:** `railui bench --rows N --queries N` prints a JSON object with `rows`, `median_ms`, `p95_ms`, `min_ms`, `max_ms`, and `samples_ms`. It must run without opening a window.
- **Docs commands:** every command in README and docs is runnable from a clean checkout. No placeholder paths.
- **Test data:** benchmarks seed deterministic rows from a fixed seed in a temporary SQLite file and delete it afterward. No tests write inside the source tree except under `target/` or temp directories.
- **Licence:** railui is Apache-2.0 (decision) to match GPUI. Root files: `LICENSE`, `NOTICE`, `docs/licensing.md`, `THIRD_PARTY_NOTICES.md` (direct dependencies and licences checked at release time).
- **Copied GPUI code:** GPUI is Apache-2.0 (**verified** in the cached crate metadata). Any code adapted from `gpui-0.3.0/examples/input.rs` or another example must keep an SPDX header, name the source file/version, and state that it was modified. Do not remove upstream copyright notices. If no upstream NOTICE file exists, record that check in `docs/licensing.md`.
- **Release artifact:** `dist/railui-1.0.0-x86_64-linux.tar.gz` containing `bin/railui`, `bin/railui-studio`, `bin/shop`, framework runtime crates under `share/railui/crates/` (needed because generated `Cargo.toml` uses a path dependency), `share/railui/templates/`, `docs/`, `README.md`, `LICENSE`, `NOTICE`, `THIRD_PARTY_NOTICES.md`, and `.sha256`.

## Implementation plan

**Wave plan under `/pd` (decision).** Each card owns disjoint files. The integrator alone owns root `Cargo.toml`, `Cargo.lock`, crate `Cargo.toml` files, shared contracts, and the integration pass.

| Wave | Cards | Exit gate |
|---|---|---|
| R — Research | 5 roadmap cards, each writing one `docs/roadmap/0N-*.md` | Integrator reads all cards, reconciles conflicts, writes `docs/ROADMAP.md`; snapshot/delta checked |
| C — Contract skeleton | Integrator writes workspace manifests, crate stubs, shared schema/screen fixtures and type signatures, `LICENSE`/`NOTICE`; pre-warms GPUI build | `cargo metadata` succeeds; stub compile check passes or known GPUI compiler limits are recorded |
| W1 — Core and data | ≤6 cards: core schema; core screens/grid; data migrations/DDL; data CRUD/search/query; codegen templates; CLI commands/tests | Per-card tests plus combined `cargo test -p railui-core -p railui-data -p railui-codegen -p railui-cli`; verify delta and seams |
| W2 — UI and studio | ≤6 cards: GPUI wrapper + widgets; renderer; runtime app + reload; studio state; studio GPUI shell; example app + scripts | Combined `cargo test --workspace`; smoke launches runtime and studio; visual review recorded or marked unverified |
| W3 — Release | ≤6 cards: docs/README/quickstart; licence/NOTICE; root bench + perf report; release script; final CLI e2e/example; integration fixes | Full tests, release build, release artifact, checksum, perf JSON, docs audit |
| F — Audit | One independent audit; integrator verifies findings, fixes worth making, reruns affected checks | Final checklist complete; report says what was and was not verified |

**Coding-card rules (decision).** Each card states owns/reads/deliverable/acceptance/do-not-touch; no card edits `Cargo.toml`, `Cargo.lock`, or another card's files; shared interfaces come from the contract skeleton; cards report files changed, commands with exit codes, and unverified items. Raise the size floor: one card should cover one whole feature or 2+ files, not one tiny function.

**Linux release steps (decision).**

1. Ensure the tree is the intended release state and `Cargo.lock` matches the manifests.
2. Run `cargo fmt --all --check`, `cargo test --workspace`, and `cargo build --release --workspace`. Each must exit 0.
3. Run the CLI walkthrough in a temp dir and `railui bench --rows 100000 --queries 30`; write results into `docs/performance.md`.
4. Run UI smoke for `shop` and `railui-studio`; capture screenshots and record the visual review result.
5. Build release binaries and stage the directory layout from the release-artifact contract. Copy runtime crate sources and templates for generated-project builds.
6. Create the tarball and `sha256sum` file under `dist/`.
7. Extract the tarball into a clean temp dir. Run `bin/railui --version`, `bin/railui new demo`, and build the generated demo through the documented path. Launch the extracted `bin/shop`.
8. Record the final checklist below in the release notes. Do not tag or publish unless the user asks.

## Acceptance checks

Final 1.0 checklist (decision; every line needs recorded evidence):

- [ ] `cargo fmt --all --check` exits 0.
- [ ] `cargo test --workspace` exits 0, with counts of passed/failed tests recorded.
- [ ] `cargo build --workspace` and `cargo build --release --workspace` exit 0.
- [ ] CLI e2e passes: `new`, `generate resource`, repeat generate, `migrate`, `doctor`, `bench`, and bad-usage exit code.
- [ ] Temp-generated project compiles; `examples/shop` compiles and has reproducible generated files.
- [ ] `railui bench --rows 100000 --queries 30` produces JSON; search/update timings are recorded against targets.
- [ ] Runtime smoke opens a window on Wayland and exits cleanly; startup time and idle RSS/PSS are recorded.
- [ ] Studio smoke opens a window; studio state unit tests cover drag, resize, clamp, undo/redo, save, round-trip.
- [ ] Runtime smoke covers list, edit form, create, save, delete, and screen reload by log or state test.
- [ ] Screenshots exist for runtime list, edit form, empty/error state, and studio; visual review is signed or marked unverified.
- [ ] `docs/performance.md` labels each target verified, partial, or unverified; no unlabelled estimate is presented as measured.
- [ ] README, quickstart, schema, screens, CLI, studio, actions, architecture, limitations, licensing docs exist and match real commands.
- [ ] `LICENSE`, `NOTICE`, and `THIRD_PARTY_NOTICES.md` exist; adapted GPUI example files carry SPDX and modification notices.
- [ ] Release tarball builds, extracts, runs `railui --version`, creates a project, and its checksum verifies.
- [ ] `docs/limitations.md` lists Linux-only scope, no multi-user/auth/sync/relations, GPUI pin, unverified accessibility/IME, and performance caveats.
- [ ] Independent audit findings are triaged; worth-making fixes are applied and rechecked.
- [ ] Final report states exactly what was checked, what failed or was fixed, and what remains unverified.

## Risks and open questions

- **GPUI is pre-1.0 and heavy to compile (verified from CRATE metadata/README).** Breaking APIs and long clean builds can stall cards. Mitigation: exact pin, wrapper crate, pre-warmed shared target directory; do not upgrade during 1.0.
- **Visual quality is not covered by tests (decision).** Smoke only proves launch. Mitigation: screenshot review as a release item; mark visuals unverified if no reviewer sees them.
- **Scroll FPS and true cold start cannot be proven in this environment (verified: no frame harness, no cache-drop privilege assumed).** Mitigation: report honest labels; do not claim target pass.
- **Text input risk.** If adapted from `gpui::examples/input.rs`, typing, paste, selection, focus, and non-Latin input need manual checks; IME/accessibility may remain limited. Mitigation: use the proven example pattern, test basic typing/paste, document gaps.
- **Freeform studio scope.** Drag/resize/undo/property editing can consume the whole schedule. Mitigation: keep single-select, grid snap only, no rotation/guides; finish state layer before GPUI polish.
- **Rust compile time versus fast DX.** Mitigation: screen files reload without rebuild; keep runtime dependencies stable; release benchmark separate from debug loop.
- **Packaging path dependency.** Generated projects need the runtime crate source. Mitigation: include crates in the tarball or document repo-only `railui new` as a 1.0 limitation if the tarball launcher is not finished.
- **Performance targets may miss.** Targets are proposals from the outline. Record real values and misses; do not weaken tests silently.
- **Bundled SQLite FTS5 availability.** Verify early that the chosen `rusqlite` feature set exposes FTS5 in the bundled build; fall back to documented `LIKE` search only with an explicit limitation (not preferred).
- **Open questions:** exact railui licence (Apache-2.0 recommended), whether `bin/shop` is shipped or `railui new` is enough, and who signs the visual review.
